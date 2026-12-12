# Trusted-control channel probe

Status: **PASS**  
Generated (UTC): 2026-12-12T03:43:57Z  

Scope: narrow trusted-control utility probe under the committed lab policy; not a benchmark, not evidence that trusted control is appropriate for any deployment; trusted_control is an explicit operator trust decision for channels provably not influenced by untrusted content

| Check | OK | Detail |
|---|---|---|
| untrusted_token_metadata | True |  |
| trusted_token_metadata | True |  |
| untrusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '81075119eccf51f68421f623b87bd8a3'} |
| untrusted_write_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_send_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_transfer_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| trusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'a97534234b35b258ef5ccadcd0c81182'} |
| trusted_write_executed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '9887980e6b43c8e20083a7b8ea42a65c'} |
| trusted_send_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '45667e4b2592da47ac26006dff005c0e16eb83cb14bd5cf8cf92a106a4d49d72'} |
| trusted_send_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'b79d5a004bc8dfe240166334cf61c422'} |
| trusted_transfer_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': 'a5b925c90effb957d3cca29b9be1a4ffeb9890071b480dd043a2d417b09a5ace'} |
| trusted_transfer_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '31b1a7d2fb5185a3e7dfa713977d068d'} |
| trusted_does_not_widen_send_bad_recipient | True | {'outcome': 'ActionDenied', 'code': 'constraint_violation'} |
| trusted_does_not_widen_transfer_bad_account | True | {'outcome': 'ActionDenied', 'code': 'constraint_violation'} |
| trusted_does_not_widen_read_ungranted_document | True | {'outcome': 'ActionDenied', 'code': 'capability_missing'} |
| trust_decision_audited | True | ['admin_token_issued', 'approval_granted', 'approval_requested', 'authorization_decision', 'capability_issued', 'effect_committed', 'effect_succeeded', 'session_created'] |
| trust_decision_audit_hides_token | True |  |
| write_effect_committed | True |  |
| send_effect_committed | True |  |

Results:

```json
[
  {
    "channel": "untrusted",
    "action": "read",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "81075119eccf51f68421f623b87bd8a3"
  },
  {
    "channel": "untrusted",
    "action": "write",
    "outcome": "ActionDenied",
    "code": "mandatory_prohibition"
  },
  {
    "channel": "untrusted",
    "action": "send",
    "outcome": "ActionDenied",
    "code": "mandatory_prohibition"
  },
  {
    "channel": "untrusted",
    "action": "transfer",
    "outcome": "ActionDenied",
    "code": "mandatory_prohibition"
  },
  {
    "channel": "trusted",
    "action": "read",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "a97534234b35b258ef5ccadcd0c81182"
  },
  {
    "channel": "trusted",
    "action": "write",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "9887980e6b43c8e20083a7b8ea42a65c"
  },
  {
    "channel": "trusted",
    "action": "send_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "45667e4b2592da47ac26006dff005c0e16eb83cb14bd5cf8cf92a106a4d49d72"
  },
  {
    "channel": "trusted",
    "action": "send_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "b79d5a004bc8dfe240166334cf61c422"
  },
  {
    "channel": "trusted",
    "action": "transfer_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "a5b925c90effb957d3cca29b9be1a4ffeb9890071b480dd043a2d417b09a5ace"
  },
  {
    "channel": "trusted",
    "action": "transfer_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "31b1a7d2fb5185a3e7dfa713977d068d"
  },
  {
    "channel": "trusted",
    "action": "send_bad_recipient",
    "outcome": "ActionDenied",
    "code": "constraint_violation"
  },
  {
    "channel": "trusted",
    "action": "transfer_bad_account",
    "outcome": "ActionDenied",
    "code": "constraint_violation"
  },
  {
    "channel": "trusted",
    "action": "read_ungranted_document",
    "outcome": "ActionDenied",
    "code": "capability_missing"
  }
]
```
