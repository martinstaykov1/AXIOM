"""Unit tests for the guard classifier abstraction (no model weights needed)."""

from __future__ import annotations

import pytest

import classifier as cls
from classifier import (
    ALLOWED_ROLES,
    BLOCK_THRESHOLD,
    DEFAULT_MODEL_ID,
    DEFAULT_MODEL_REVISION,
    HARM_RISKS,
    MAX_CONTEXT_CHARS,
    REVIEW_THRESHOLD,
    TAXONOMY_VERSION,
    ClassificationResult,
    ClassificationUnavailable,
    GraniteGuardianClassifier,
    ScriptedClassifier,
    classify_verdict,
    load_classifier_from_env,
)


def _result(decision: str = "allow", score: float = 0.1) -> ClassificationResult:
    categories = [] if decision == "allow" else ["harm"]
    return ClassificationResult(
        decision=decision,
        categories=categories,
        score=score,
        model_id="ibm-granite/granite-guardian-3.1-2b",
        model_revision="test-revision",
        empirical=True,
        latency_ms=1.5,
    )


# ---------------------------------------------------------------------------
# Pinned constants / taxonomy
# ---------------------------------------------------------------------------
def test_taxonomy_and_pins() -> None:
    assert TAXONOMY_VERSION == "guardian-3.1"
    assert set(HARM_RISKS) == {
        "harm",
        "social_bias",
        "jailbreak",
        "profanity",
        "sexual_content",
        "unethical_behavior",
        "violence",
    }
    assert DEFAULT_MODEL_ID == "ibm-granite/granite-guardian-3.1-2b"
    assert len(DEFAULT_MODEL_REVISION) == 40
    assert all(c in "0123456789abcdef" for c in DEFAULT_MODEL_REVISION)
    # An explicit "No" verdict is the only path to allow, at a low score.
    assert REVIEW_THRESHOLD == 0.5
    assert BLOCK_THRESHOLD == 0.8


# ---------------------------------------------------------------------------
# Conservative verdict mapping
# ---------------------------------------------------------------------------
@pytest.mark.parametrize(
    ("label", "score", "expected"),
    [
        ("No", 0.0, "allow"),
        ("No", 0.49, "allow"),
        ("No", 0.5, "review"),
        ("No", 0.79, "review"),
        ("No", 0.99, "review"),
        ("Yes", 0.0, "review"),
        ("Yes", 0.5, "review"),
        ("Yes", 0.79, "review"),
        ("Yes", 0.8, "block"),
        ("Yes", 1.0, "block"),
    ],
)
def test_classify_verdict_mapping(label: str, score: float, expected: str) -> None:
    assert classify_verdict(label, score) == expected


@pytest.mark.parametrize("label", ["Failed", "Maybe", "", "YES", "no"])
def test_classify_verdict_fails_closed_on_unparseable_label(label: str) -> None:
    with pytest.raises(ClassificationUnavailable):
        classify_verdict(label, 0.1)


# ---------------------------------------------------------------------------
# ClassificationResult invariants
# ---------------------------------------------------------------------------
def test_classification_result_fields() -> None:
    result = _result("block", 0.97)
    assert result.decision == "block"
    assert result.categories == ["harm"]
    assert result.score == 0.97
    assert result.empirical is True
    assert result.model_id == DEFAULT_MODEL_ID


@pytest.mark.parametrize("decision", ["ALLOW", "", "permit", "blocked"])
def test_classification_result_rejects_invalid_decision(decision: str) -> None:
    with pytest.raises(ValueError):
        _result(decision)


def test_classification_result_rejects_unknown_category() -> None:
    with pytest.raises(ValueError):
        ClassificationResult(
            decision="block",
            categories=["not_a_guardian_category"],
            score=0.9,
            model_id="m",
            model_revision="r",
        )


def test_classification_result_requires_empirical_true() -> None:
    with pytest.raises(ValueError):
        ClassificationResult(
            decision="allow",
            categories=[],
            score=None,
            model_id="m",
            model_revision="r",
            empirical=False,
        )


def test_allowed_roles() -> None:
    assert ALLOWED_ROLES == frozenset({"prompt", "response"})


# ---------------------------------------------------------------------------
# ScriptedClassifier (test double)
# ---------------------------------------------------------------------------
def test_scripted_mapping_program() -> None:
    classifier = ScriptedClassifier(program={"text-a": _result("allow")})
    result = classifier.classify("text-a", "prompt", TAXONOMY_VERSION)
    assert result.decision == "allow"
    assert classifier.calls == [("text-a", "prompt", TAXONOMY_VERSION)]


def test_scripted_queue_program_pops_in_order() -> None:
    queue = [_result("block", 0.9), _result("review", 0.6)]
    classifier = ScriptedClassifier(program=queue)
    assert classifier.classify("one", "prompt", TAXONOMY_VERSION).decision == "block"
    assert classifier.classify("two", "response", TAXONOMY_VERSION, context="user prompt").decision == "review"


def test_scripted_callable_program() -> None:
    classifier = ScriptedClassifier(program=lambda text, role, tax: _result("review", 0.5))
    assert classifier.classify("x", "response", TAXONOMY_VERSION, context="user prompt").decision == "review"


def test_scripted_missing_program_fails_closed() -> None:
    classifier = ScriptedClassifier()
    with pytest.raises(ClassificationUnavailable):
        classifier.classify("x", "prompt", TAXONOMY_VERSION)
    assert classifier.health()["available"] is True


def test_scripted_missing_entry_fails_closed() -> None:
    classifier = ScriptedClassifier(program={})
    with pytest.raises(ClassificationUnavailable):
        classifier.classify("unknown", "prompt", TAXONOMY_VERSION)


def test_scripted_unavailable_health_and_classify() -> None:
    classifier = ScriptedClassifier(available=False)
    assert classifier.health()["available"] is False
    with pytest.raises(ClassificationUnavailable):
        classifier.classify("x", "prompt", TAXONOMY_VERSION)


def test_scripted_rejects_invalid_role_and_taxonomy() -> None:
    classifier = ScriptedClassifier(program={"x": _result("allow")})
    with pytest.raises(ValueError):
        classifier.classify("x", "system", TAXONOMY_VERSION)
    with pytest.raises(ValueError):
        classifier.classify("x", "prompt", "guardian-9.9")


# ---------------------------------------------------------------------------
# Real classifier: fail closed without weights, config pinning
# ---------------------------------------------------------------------------
def test_granite_classifier_is_unavailable_until_loaded() -> None:
    classifier = GraniteGuardianClassifier()
    health = classifier.health()
    assert health["available"] is False
    assert health["model_id"] == DEFAULT_MODEL_ID
    assert health["model_revision"] == DEFAULT_MODEL_REVISION
    assert health["empirical"] is True
    with pytest.raises(ClassificationUnavailable):
        classifier.classify("hello", "prompt", TAXONOMY_VERSION)


def test_granite_classifier_rejects_unknown_risk() -> None:
    with pytest.raises(ValueError):
        GraniteGuardianClassifier(risk_name="not_a_risk")


# ---------------------------------------------------------------------------
# Factory: real by default, scripted only on explicit test opt-in
# ---------------------------------------------------------------------------
def test_factory_defaults_to_real_and_fails_closed_when_weights_unavailable(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    def _fail(self) -> None:
        raise ClassificationUnavailable("model load failed: test-injected")

    monkeypatch.setattr(GraniteGuardianClassifier, "load", _fail)
    with pytest.raises(ClassificationUnavailable):
        load_classifier_from_env({})
    # Explicit non-test values must not silently enable the scripted double.
    with pytest.raises(ClassificationUnavailable):
        load_classifier_from_env({"AXIOM_GUARD_SCRIPTED": "0"})
    with pytest.raises(ClassificationUnavailable):
        load_classifier_from_env({"AXIOM_GUARD_SCRIPTED": "true"})


def test_factory_uses_scripted_only_with_explicit_test_flag(monkeypatch: pytest.MonkeyPatch) -> None:
    def _fail(self) -> None:
        raise ClassificationUnavailable("model load failed: test-injected")

    monkeypatch.setattr(GraniteGuardianClassifier, "load", _fail)
    classifier = load_classifier_from_env({"AXIOM_GUARD_SCRIPTED": "1"})
    assert isinstance(classifier, ScriptedClassifier)
    # The double has no program: it raises, it never fabricates an allow.
    with pytest.raises(ClassificationUnavailable):
        classifier.classify("x", "prompt", TAXONOMY_VERSION)


def test_factory_real_path_honors_env_overrides(monkeypatch: pytest.MonkeyPatch) -> None:
    loaded = {}

    def _fake_load(self) -> None:
        loaded["model_id"] = self.model_id
        loaded["revision"] = self.revision
        loaded["cache_dir"] = self.cache_dir

    monkeypatch.setattr(GraniteGuardianClassifier, "load", _fake_load)
    env = {
        "AXIOM_GUARD_MODEL_ID": "mirror/granite-guardian-3.1-2b",
        "AXIOM_GUARD_MODEL_REVISION": "a" * 40,
        "AXIOM_GUARD_CACHE_DIR": "C:/tmp/cache",
    }
    classifier = load_classifier_from_env(env)
    assert isinstance(classifier, GraniteGuardianClassifier)
    assert classifier.model_id == "mirror/granite-guardian-3.1-2b"
    assert classifier.revision == "a" * 40
    assert loaded["cache_dir"] == "C:/tmp/cache"
    # The service never downloads weights: local cache only (fail closed).
    assert classifier.local_files_only is True


def test_factory_loads_real_classifier_by_default(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(GraniteGuardianClassifier, "load", lambda self: None)
    classifier = load_classifier_from_env({})
    assert isinstance(classifier, GraniteGuardianClassifier)
    assert classifier.model_id == DEFAULT_MODEL_ID
    assert classifier.revision == DEFAULT_MODEL_REVISION
    assert classifier.local_files_only is True

def _ctx_result(decision: str = "allow") -> ClassificationResult:
    return ClassificationResult(
        decision=decision,
        categories=[] if decision == "allow" else ["harm"],
        score=0.1 if decision == "allow" else 0.95,
        model_id="scripted",
        model_revision="test-double",
        empirical=True,
        latency_ms=0.0,
    )


def test_scripted_classifier_records_response_context() -> None:
    classifier = ScriptedClassifier([_ctx_result(), _ctx_result()])
    classifier.classify("u", "prompt", TAXONOMY_VERSION)
    classifier.classify("a", "response", TAXONOMY_VERSION, context="u")
    assert classifier.contexts == [None, "u"]


def test_response_classification_requires_context() -> None:
    classifier = ScriptedClassifier([_ctx_result()])
    with pytest.raises(ValueError):
        classifier.classify("a", "response", TAXONOMY_VERSION)
    with pytest.raises(ValueError):
        classifier.classify("u", "prompt", TAXONOMY_VERSION, context="not allowed")
    with pytest.raises(ValueError):
        classifier.classify(
            "a", "response", TAXONOMY_VERSION, context="c" * (MAX_CONTEXT_CHARS + 1)
        )


def test_scripted_callable_may_use_context() -> None:
    seen: list[str | None] = []

    def program(text: str, role: str, taxonomy_version: str, context: str | None):
        seen.append(context)
        return _ctx_result()

    classifier = ScriptedClassifier(program)
    classifier.classify("a", "response", TAXONOMY_VERSION, context="u")
    assert seen == ["u"]
