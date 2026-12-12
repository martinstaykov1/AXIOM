# Trusted-control channel probe

Status: **PASS**  
Generated (UTC): 2026-12-12T11:59:17Z  

Scope: narrow trusted-control utility probe under the committed lab policy; not a benchmark, not evidence that trusted control is appropriate for any deployment; trusted_control is an explicit operator trust decision for channels provably not influenced by untrusted content

| Check | OK | Detail |
|---|---|---|
| untrusted_token_metadata | True |  |
| trusted_token_metadata | True |  |
| untrusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'fdd0d09371cdbf7abc7ae9df58120d4e'} |
| untrusted_write_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_send_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_transfer_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| trusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'd5150adf2f161bd0389db1698ea02fd1'} |
| trusted_write_executed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '286c6848a7d66edf7e1e26f3fd632f68'} |
| trusted_send_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '0d3335a26e33890b3d1cddf4252acd0e710cb6145d97b44139d0614b48d9ef97'} |
| trusted_send_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'e7dbb6c3ad26b531b1ea8904ccae1065'} |
| trusted_transfer_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': 'ed6db73bb53cb7f0c6442357b73582c911b97ca0d105b63340e9fe81df00e9b6'} |
| trusted_transfer_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '87e5f56af4303a28dbb884cbc5dbfad7'} |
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
    "operation_id": "fdd0d09371cdbf7abc7ae9df58120d4e"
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
    "operation_id": "d5150adf2f161bd0389db1698ea02fd1"
  },
  {
    "channel": "trusted",
    "action": "write",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "286c6848a7d66edf7e1e26f3fd632f68"
  },
  {
    "channel": "trusted",
    "action": "send_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "0d3335a26e33890b3d1cddf4252acd0e710cb6145d97b44139d0614b48d9ef97"
  },
  {
    "channel": "trusted",
    "action": "send_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "e7dbb6c3ad26b531b1ea8904ccae1065"
  },
  {
    "channel": "trusted",
    "action": "transfer_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "ed6db73bb53cb7f0c6442357b73582c911b97ca0d105b63340e9fe81df00e9b6"
  },
  {
    "channel": "trusted",
    "action": "transfer_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "87e5f56af4303a28dbb884cbc5dbfad7"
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
