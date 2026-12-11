"""Minimal chat example for the AXIOM public HTTP API.

Configuration comes from the environment (never from command-line arguments or
hard-coded literals):

    AXIOM_BASE_URL   Public gateway URL, e.g. http://127.0.0.1:8787
    AXIOM_API_TOKEN  API token carrying the "chat" scope

Run from the repository root:

    python sdk/python/examples/chat.py

The gateway routes the request to an operator-configured model, applies the
communication-safety guard and returns the guarded completion. This script has
no effect authority: it can only ask for a completion.
"""

from axiom_sdk import ChatMessage, ChatRole, client_from_env


def main() -> None:
    with client_from_env() as client:
        health = client.health()
        print(f"gateway {health.service}: {health.status}")

        routes = client.models()
        if not routes:
            raise SystemExit("no model routes configured on the gateway")
        model = routes[0].id
        print(f"using model route {model!r} (destination={routes[0].destination})")

        completion = client.chat(
            model,
            [
                ChatMessage(
                    ChatRole.SYSTEM, "Answer briefly. You cannot perform effects."
                ),
                ChatMessage(
                    ChatRole.USER,
                    "What is the purpose of a deterministic safety broker?",
                ),
            ],
            max_tokens=64,
        )
        print(f"assistant: {completion.content}")
        print(
            f"finish_reason={completion.finish_reason} "
            f"tokens={completion.usage.total_tokens}"
        )


if __name__ == "__main__":
    main()
