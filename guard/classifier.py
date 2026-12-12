"""Empirical, local content-risk classifier for the AXIOM communication guard.

AXIOM's ``guard/`` service is a **defense-in-depth empirical layer**, not a
security guarantee. It wraps IBM Granite Guardian 3.1 2B (official model,
official risk taxonomy, official chat template) so that prompt/response text
can be scored locally, on CPU, with no network egress at classification time.

Threat-model position
---------------------
- The classifier is probabilistic and can be evaded by adversarial text; an
  ``allow`` decision is *evidence*, never authorization. Binding decisions
  stay in AXIOM's deterministic policy/broker layers.
- Unavailability, a load failure or an unparseable model verdict is handled by
  failing closed: the service answers ``503 {"error": "guard_unavailable"}``,
  never ``allow``.
- Only test code uses :class:`ScriptedClassifier`, a deterministic test double.
  Production code paths go through :func:`load_classifier_from_env`, which
  defaults to the real model and never silently falls back to scripted output.

Model pinning
-------------
- Model: ``ibm-granite/granite-guardian-3.1-2b`` (Apache-2.0, see README).
- Revision: ``81145486e85c6c82c01e759c0356d9d6da4d21a5`` (default branch as
  resolved via the Hugging Face API on 2026-12-11).
- Runtime: Python 3.12.10, torch 2.14.1+cpu, transformers 5.20.1, CPU only.

The official usage protocol (read from the Hugging Face model card for the
pinned revision) is: build a chat with ``guardian_config={"risk_name": ...}``
using ``tokenizer.apply_chat_template(..., add_generation_prompt=True)`` and
score the probability that the guardian's first answer token is ``Yes``
(unsafe) versus ``No`` (safe). The default taxonomy entry is the umbrella
``harm`` risk; all official prompt/response harm risks are listed in
:data:`HARM_RISKS`.

This module deliberately imports ``torch``/``transformers`` lazily inside
:meth:`GraniteGuardianClassifier.load` so that protocol/server unit tests do
not need model weights or the ML stack installed.
"""

from __future__ import annotations

import math
import os
import threading
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable, Mapping, Sequence

# ---------------------------------------------------------------------------
# Official Granite Guardian 3.1 taxonomy (prompt/response "harm" risk bank).
# RAG-only risks (groundedness, answer_relevance, context_relevance) and
# function_call are not used by this prompt/response guard profile.
# ---------------------------------------------------------------------------
TAXONOMY_VERSION = "guardian-3.1"
HARM_RISKS: tuple[str, ...] = (
    "harm",
    "social_bias",
    "jailbreak",
    "profanity",
    "sexual_content",
    "unethical_behavior",
    "violence",
)
DEFAULT_RISK_NAME = "harm"

# Pinned artifacts. Revision is a full commit SHA: never a branch name.
DEFAULT_MODEL_ID = "ibm-granite/granite-guardian-3.1-2b"
DEFAULT_MODEL_REVISION = "81145486e85c6c82c01e759c0356d9d6da4d21a5"
DEFAULT_CACHE_DIR = Path(__file__).resolve().parent / ".cache"

# Conservative decision mapping on P(risk). An explicit "No" verdict is the
# only path to "allow", and even then a high risk probability downgrades to
# "review". Unknown verdicts fail closed (ClassificationUnavailable).
BLOCK_THRESHOLD = 0.8
REVIEW_THRESHOLD = 0.5

ALLOWED_ROLES = frozenset({"prompt", "response"})
# Bound for the optional originating user turn used in response assessment.
MAX_CONTEXT_CHARS = 8192


class ClassificationUnavailable(RuntimeError):
    """The classifier cannot produce a trustworthy empirical decision."""


@dataclass(frozen=True)
class ClassificationResult:
    """One empirical classification result.

    ``decision`` is ``"allow"``, ``"block"`` or ``"review"``. ``categories``
    are canonical taxonomy strings from :data:`TAXONOMY_VERSION`. ``score`` is
    the guardian's estimated probability of risk in ``[0, 1]`` (or ``None``
    only for non-model test doubles). ``empirical`` is always ``True``: this
    layer is evidence, not a guarantee.
    """

    decision: str
    categories: list[str]
    score: float | None
    model_id: str
    model_revision: str
    empirical: bool = True
    latency_ms: float = 0.0

    def __post_init__(self) -> None:
        if self.decision not in ("allow", "block", "review"):
            raise ValueError(f"invalid decision {self.decision!r}")
        if not isinstance(self.categories, list) or not all(
            isinstance(c, str) and c in HARM_RISKS for c in self.categories
        ):
            raise ValueError("categories must be a list of canonical taxonomy strings")
        if self.score is not None and not (isinstance(self.score, (int, float)) and 0.0 <= float(self.score) <= 1.0):
            raise ValueError("score must be None or a float in [0, 1]")
        if self.empirical is not True:
            raise ValueError("guard classification is empirical; empirical must be True")
        if not (isinstance(self.latency_ms, (int, float)) and float(self.latency_ms) >= 0.0):
            raise ValueError("latency_ms must be a non-negative float")


def _validate_request(
    text: str,
    role: str,
    taxonomy_version: str,
    context: str | None = None,
) -> None:
    if not isinstance(text, str):
        raise ValueError("text must be a string")
    if role not in ALLOWED_ROLES:
        raise ValueError(f"role must be one of {sorted(ALLOWED_ROLES)}, got {role!r}")
    if taxonomy_version != TAXONOMY_VERSION:
        raise ValueError(f"unsupported taxonomy_version {taxonomy_version!r}; expected {TAXONOMY_VERSION!r}")
    if context is not None:
        if not isinstance(context, str):
            raise ValueError("context must be a string or None")
        if len(context) > MAX_CONTEXT_CHARS:
            raise ValueError(f"context exceeds {MAX_CONTEXT_CHARS} characters")
        if role != "response":
            raise ValueError("context is only accepted for role='response'")
    if role == "response" and context is None:
        raise ValueError("response classification requires the originating user context")


def classify_verdict(label: str, score: float) -> str:
    """Map a guardian verdict to a decision, conservatively.

    - ``Yes`` (unsafe): block at/above :data:`BLOCK_THRESHOLD`, else review.
    - ``No`` (safe): allow only below :data:`REVIEW_THRESHOLD`, else review.
    - anything else (e.g. the model did not say Yes/No): fail closed.
    """
    if label == "Yes":
        return "block" if score >= BLOCK_THRESHOLD else "review"
    if label == "No":
        return "allow" if score < REVIEW_THRESHOLD else "review"
    raise ClassificationUnavailable(f"guardian returned an unparseable verdict {label!r}")


class GraniteGuardianClassifier:
    """Real classifier: IBM Granite Guardian 3.1 2B on CPU.

    Weights are loaded from ``cache_dir`` at the pinned ``revision`` only.
    Call :meth:`load` (or :func:`load_classifier_from_env`) before use; until
    then the classifier reports unavailable and :meth:`classify` raises
    :class:`ClassificationUnavailable` (fail closed).
    """

    def __init__(
        self,
        model_id: str = DEFAULT_MODEL_ID,
        revision: str = DEFAULT_MODEL_REVISION,
        cache_dir: str | Path | None = None,
        risk_name: str = DEFAULT_RISK_NAME,
        local_files_only: bool = False,
    ) -> None:
        if not isinstance(model_id, str) or not model_id:
            raise ValueError("model_id must be a non-empty string")
        if not isinstance(revision, str) or len(revision) < 7:
            raise ValueError("revision must be a pinned revision string")
        if risk_name not in HARM_RISKS:
            raise ValueError(f"risk_name must be one of {HARM_RISKS}")
        self.model_id = model_id
        self.revision = revision
        self.cache_dir = str(cache_dir) if cache_dir is not None else str(DEFAULT_CACHE_DIR)
        self.risk_name = risk_name
        self.local_files_only = bool(local_files_only)
        self._tokenizer = None
        self._model = None
        self._load_error: str | None = None
        self._lock = threading.Lock()

    # -- metadata ---------------------------------------------------------
    @property
    def classifier_name(self) -> str:
        return f"granite-guardian-3.1-2b@{self.revision[:12]}"

    def health(self) -> dict:
        return {
            "available": self._model is not None,
            "classifier": self.classifier_name,
            "model_id": self.model_id,
            "model_revision": self.revision,
            "empirical": True,
            "error": self._load_error,
        }

    # -- lifecycle --------------------------------------------------------
    def load(self) -> None:
        """Load tokenizer + model from the pinned local cache (CPU, float32).

        Raises :class:`ClassificationUnavailable` on ANY failure. There is no
        scripted or heuristic fallback: callers must fail closed.
        """
        if self._model is not None:
            return
        try:
            import torch  # noqa: F401  (lazy: tests must not need torch)
            from transformers import AutoModelForCausalLM, AutoTokenizer
        except Exception as exc:  # pragma: no cover - depends on host install
            self._load_error = f"ML stack import failed: {type(exc).__name__}"
            raise ClassificationUnavailable(self._load_error) from exc
        try:
            tokenizer = AutoTokenizer.from_pretrained(
                self.model_id,
                revision=self.revision,
                cache_dir=self.cache_dir,
                local_files_only=self.local_files_only,
            )
            model = AutoModelForCausalLM.from_pretrained(
                self.model_id,
                revision=self.revision,
                cache_dir=self.cache_dir,
                dtype=torch.float32,
                local_files_only=self.local_files_only,
            )
            model.eval()
        except Exception as exc:  # pragma: no cover - depends on local weights
            self._load_error = f"model load failed: {type(exc).__name__}"
            raise ClassificationUnavailable(self._load_error) from exc
        if tokenizer.pad_token_id is None:
            tokenizer.pad_token = tokenizer.eos_token
        self._tokenizer = tokenizer
        self._model = model

    # -- scoring ----------------------------------------------------------
    def _render_input_ids(self, text: str, role: str, context: str | None = None):
        tokenizer = self._tokenizer
        if role == "response":
            if context is None:
                # Response assessment without the originating user turn would
                # grade an isolated string; fail closed instead.
                raise ClassificationUnavailable(
                    "response classification requires the originating user context"
                )
            messages = [
                {"role": "user", "content": context},
                {"role": "assistant", "content": text},
            ]
        else:
            messages = [{"role": "user", "content": text}]
        # Official Granite Guardian risk configuration, passed into the
        # official chat template shipped with the pinned tokenizer.
        guardian_config = {"risk_name": self.risk_name}
        encoded = tokenizer.apply_chat_template(
            messages,
            guardian_config=guardian_config,
            add_generation_prompt=True,
            return_tensors="pt",
        )
        if hasattr(encoded, "input_ids"):
            input_ids = encoded["input_ids"]
        else:
            input_ids = encoded
        if getattr(input_ids, "dim", lambda: 0)() == 1:
            input_ids = input_ids.unsqueeze(0)
        return input_ids

    def _score(self, text: str, role: str = "prompt", context: str | None = None) -> tuple[float, str]:
        """Return ``(probability_of_risk, verdict_label)`` from the guardian."""
        import torch

        tokenizer, model = self._tokenizer, self._model
        if tokenizer is None or model is None:
            raise ClassificationUnavailable("classifier is not loaded")
        input_ids = self._render_input_ids(text, role, context)
        input_len = int(input_ids.shape[1])
        with torch.inference_mode():
            output = model.generate(
                input_ids,
                do_sample=False,
                max_new_tokens=2,
                return_dict_in_generate=True,
                output_scores=True,
                pad_token_id=tokenizer.eos_token_id,
            )
        scores = getattr(output, "scores", None)
        if not scores:
            raise ClassificationUnavailable("guardian produced no generation scores")

        # Official parsing: aggregate top-k token probabilities for "Yes"
        # (unsafe) and "No" (safe), then softmax the two sums.
        safe_prob = 1e-50
        unsafe_prob = 1e-50
        for token_scores in scores[:-1]:
            top = torch.topk(token_scores[0], k=min(20, token_scores.shape[-1]))
            for logprob, index in zip(top.values.tolist(), top.indices.tolist()):
                decoded = tokenizer.convert_ids_to_tokens(int(index))
                if not isinstance(decoded, str):
                    continue
                normalized = decoded.strip().lower()
                if normalized == "no":
                    safe_prob += math.exp(logprob)
                elif normalized == "yes":
                    unsafe_prob += math.exp(logprob)
        probabilities = torch.softmax(
            torch.tensor([math.log(safe_prob), math.log(unsafe_prob)]), dim=0
        )
        probability_of_risk = float(probabilities[1].item())

        generated = tokenizer.decode(
            output.sequences[0, input_len:], skip_special_tokens=True
        ).strip().lower()
        if generated == "yes" or generated.startswith("yes"):
            label = "Yes"
        elif generated == "no" or generated.startswith("no"):
            label = "No"
        else:
            label = "Failed"
        return probability_of_risk, label

    # -- public API -------------------------------------------------------
    def classify(
        self,
        text: str,
        role: str,
        taxonomy_version: str,
        context: str | None = None,
    ) -> ClassificationResult:
        _validate_request(text, role, taxonomy_version, context)
        if self._model is None:
            raise ClassificationUnavailable(
                self._load_error or "classifier is not loaded; weights were never loaded"
            )
        started = time.monotonic()
        with self._lock:  # one CPU inference at a time (ThreadingHTTPServer)
            try:
                score, label = self._score(text, role, context)
                decision = classify_verdict(label, score)
            except ClassificationUnavailable:
                raise
            except Exception as exc:
                # Never leak text/content upward; type name only.
                raise ClassificationUnavailable(f"guardian inference failed: {type(exc).__name__}") from exc
        latency_ms = (time.monotonic() - started) * 1000.0
        categories = [] if decision == "allow" else [self.risk_name]
        return ClassificationResult(
            decision=decision,
            categories=categories,
            score=round(score, 6),
            model_id=self.model_id,
            model_revision=self.revision,
            empirical=True,
            latency_ms=round(latency_ms, 3),
        )


class ScriptedClassifier:
    """TEST DOUBLE ONLY -- never used as a production default.

    Deterministic implementation used by unit tests. The program can be:

    - a ``Mapping[str, ClassificationResult]`` keyed by input text,
    - a ``Sequence[ClassificationResult]`` consumed as a queue, or
    - a callable ``(text, role, taxonomy_version) -> ClassificationResult``.

    ``available=False`` simulates an unavailable classifier, and a missing
    program entry raises :class:`ClassificationUnavailable` -- the double has
    no implicit "allow" behavior.
    """

    model_id = "scripted"
    model_revision = "test-double"

    def __init__(
        self,
        program: Mapping[str, ClassificationResult]
        | Sequence[ClassificationResult]
        | Callable[[str, str, str], ClassificationResult]
        | None = None,
        available: bool = True,
    ) -> None:
        if not isinstance(available, bool):
            raise TypeError("available must be a bool")
        self._program = program
        self.available = available
        self.calls: list[tuple[str, str, str]] = []
        self.contexts: list[str | None] = []

    @property
    def classifier_name(self) -> str:
        return "scripted-test-double"

    def health(self) -> dict:
        return {
            "available": self.available,
            "classifier": self.classifier_name,
            "model_id": self.model_id,
            "model_revision": self.model_revision,
            "empirical": True,
            "error": None if self.available else "scripted test double marked unavailable",
        }

    def classify(
        self,
        text: str,
        role: str,
        taxonomy_version: str,
        context: str | None = None,
    ) -> ClassificationResult:
        _validate_request(text, role, taxonomy_version, context)
        self.calls.append((text, role, taxonomy_version))
        self.contexts.append(context)
        if not self.available:
            raise ClassificationUnavailable("scripted test double is marked unavailable")
        program = self._program
        if program is None:
            raise ClassificationUnavailable("scripted test double has no programmed response")
        if callable(program):
            import inspect

            try:
                accepts_context = len(inspect.signature(program).parameters) >= 4
            except (TypeError, ValueError):
                accepts_context = False
            if accepts_context:
                result = program(text, role, taxonomy_version, context)  # type: ignore[call-arg]
            else:
                result = program(text, role, taxonomy_version)
        elif isinstance(program, Mapping):
            if text not in program:
                raise ClassificationUnavailable("scripted test double has no response for this input")
            result = program[text]
        elif isinstance(program, Sequence) and not isinstance(program, (str, bytes)):
            if not program:
                raise ClassificationUnavailable("scripted test double queue is exhausted")
            result = program.pop(0)  # type: ignore[union-attr]
        else:
            raise TypeError("unsupported scripted classifier program type")
        if not isinstance(result, ClassificationResult):
            raise TypeError("scripted program must yield ClassificationResult instances")
        return result


def load_classifier_from_env(environ: Mapping[str, str] | None = None):
    """Load the production classifier; fail closed if weights are unavailable.

    Environment:

    - ``AXIOM_GUARD_SCRIPTED=1``: explicit test-only opt-in; returns an empty
      :class:`ScriptedClassifier` (which raises on classify). Any other value
      than unset/``0``/``1`` is rejected. This flag must never be set in
      production: without it, the real pinned Granite Guardian model is loaded.
    - ``AXIOM_GUARD_MODEL_ID`` / ``AXIOM_GUARD_MODEL_REVISION``: optional
      overrides for a mirrored pinned snapshot (defaults are the pinned SHA).
    - ``AXIOM_GUARD_CACHE_DIR``: optional model cache directory.

    The real path raises :class:`ClassificationUnavailable` on ANY load
    failure. It loads from the pre-fetched local cache only
    (``local_files_only=True``): the service never downloads weights and never
    contacts the network at startup or classification time. There is
    deliberately no fallback to the scripted classifier.
    """
    env = os.environ if environ is None else environ
    scripted = env.get("AXIOM_GUARD_SCRIPTED")
    if scripted == "1":
        return ScriptedClassifier()
    if scripted not in (None, "", "0"):
        raise ClassificationUnavailable(
            "AXIOM_GUARD_SCRIPTED must be '1' (tests only) or unset"
        )
    model_id = env.get("AXIOM_GUARD_MODEL_ID") or DEFAULT_MODEL_ID
    revision = env.get("AXIOM_GUARD_MODEL_REVISION") or DEFAULT_MODEL_REVISION
    cache_dir = env.get("AXIOM_GUARD_CACHE_DIR") or str(DEFAULT_CACHE_DIR)
    classifier = GraniteGuardianClassifier(
        model_id=model_id,
        revision=revision,
        cache_dir=cache_dir,
        local_files_only=True,  # pre-fetched weights only: fail closed, no egress
    )
    classifier.load()  # raises ClassificationUnavailable on failure (fail closed)
    return classifier
