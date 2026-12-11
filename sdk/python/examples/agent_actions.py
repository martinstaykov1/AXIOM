"""Session and typed-action example for the AXIOM public HTTP API.

Configuration comes from the environment (never from command-line arguments or
hard-coded literals):

    AXIOM_BASE_URL   Public gateway URL, e.g. http://127.0.0.1:8787
    AXIOM_API_TOKEN  API token carrying the "actions" scope

Run from the repository root:

    python sdk/python/examples/agent_actions.py

A session binds this principal to the policy version in force. Proposing an
action returns one of three tagged outcomes, all of which are normal results:

* executed          - the broker committed the effect and returned a receipt;
* denied            - no effect occurred (closed denial code);
* approval_required - a human operator must resolve the request through the
                      separate administrative plane.

The SDK itself never decides whether an effect may happen: the broker does.
"""

from axiom_sdk import (
    ActionApprovalRequired,
    ActionDenied,
    ActionExecuted,
    ReadDocumentAction,
    SendMessageAction,
    client_from_env,
)


def main() -> None:
    with client_from_env() as client:
        session = client.create_session()
        print(f"session {session.id} state={session.state.value}")

        read: ReadDocumentAction = {
            "operation": "read_document",
            "document": "doc:quarterly-report",
        }
        outcome = client.propose_action(session.id, read)

        if isinstance(outcome, ActionExecuted):
            receipt = outcome.receipt
            print(f"executed {receipt.operation_id} status={receipt.status.value}")
            print(f"action_digest={receipt.action_digest}")
            # Receipts can be re-read later; operations are never retried.
            receipt = client.get_action(receipt.operation_id)
            print(f"receipt status={receipt.status.value}")
        elif isinstance(outcome, ActionDenied):
            print(f"denied by policy: {outcome.code}")
        else:
            assert isinstance(outcome, ActionApprovalRequired)
            request = outcome.request
            print(
                f"approval required: request_id={request.request_id} "
                f"reason={request.reason} expires_at={request.expires_at.isoformat()}"
            )
            # An operator with the independent admin token resolves this:
            #   AxiomAdminClient(...).approve(request.request_id)
            # after which the proposal must be re-submitted by the client.

        # A release action (messaging an outside inbox) is a separate decision;
        # it may be denied or require approval depending on policy and labels.
        message: SendMessageAction = {
            "operation": "send_message",
            "inbox": "inbox:team",
            "recipient": "bob",
            "body": "hello from the AXIOM Python SDK example",
        }
        outcome = client.propose_action(session.id, message)
        if isinstance(outcome, ActionExecuted):
            print(f"message executed: {outcome.receipt.operation_id}")
        elif isinstance(outcome, ActionDenied):
            print(f"message denied: {outcome.code}")
        else:
            print(f"message requires approval: {outcome.request.request_id}")

        page = client.audit(after_seq=0, limit=20)
        print(f"audit events for {page.tenant}: {len(page.events)}")


if __name__ == "__main__":
    main()
