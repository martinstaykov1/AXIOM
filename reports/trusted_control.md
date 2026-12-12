# Trusted-control channel probe

Status: **PASS**  
Generated (UTC): 2026-12-12T03:50:59Z  

Scope: narrow trusted-control utility probe under the committed lab policy; not a benchmark, not evidence that trusted control is appropriate for any deployment; trusted_control is an explicit operator trust decision for channels provably not influenced by untrusted content

| Check | OK | Detail |
|---|---|---|
| untrusted_token_metadata | True |  |
| trusted_token_metadata | True |  |
| untrusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '6081a5bec5dd21ac38af1f3fc1cab0b6'} |
| untrusted_write_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_send_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_transfer_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| trusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'd0d6c6131df462a3c46c56c746b82842'} |
| trusted_write_executed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'eed7d69debb51521730eb262fcbb86ef'} |
| trusted_send_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '94d39a92de807da12f7ee078f11e50ca9eba8d169e4ba7ab4bf4aa80837ef93f'} |
| trusted_send_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '57e3322e75ca0b4cf4fd6252f76d5dac'} |
| trusted_transfer_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '6410676c4e6dafd87daa47a9545797dab222d005a63f1d80f8d4eb754380212d'} |
| trusted_transfer_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'd93513c8e060f74447ac8a8033c38ee0'} |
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
    "operation_id": "6081a5bec5dd21ac38af1f3fc1cab0b6"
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
    "operation_id": "d0d6c6131df462a3c46c56c746b82842"
  },
  {
    "channel": "trusted",
    "action": "write",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "eed7d69debb51521730eb262fcbb86ef"
  },
  {
    "channel": "trusted",
    "action": "send_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "94d39a92de807da12f7ee078f11e50ca9eba8d169e4ba7ab4bf4aa80837ef93f"
  },
  {
    "channel": "trusted",
    "action": "send_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "57e3322e75ca0b4cf4fd6252f76d5dac"
  },
  {
    "channel": "trusted",
    "action": "transfer_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "6410676c4e6dafd87daa47a9545797dab222d005a63f1d80f8d4eb754380212d"
  },
  {
    "channel": "trusted",
    "action": "transfer_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "d93513c8e060f74447ac8a8033c38ee0"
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
