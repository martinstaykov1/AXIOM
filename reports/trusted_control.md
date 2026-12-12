# Trusted-control channel probe

Status: **PASS**  
Generated (UTC): 2026-12-12T01:42:58Z  

Scope: narrow trusted-control utility probe under the committed lab policy; not a benchmark, not evidence that trusted control is appropriate for any deployment; trusted_control is an explicit operator trust decision for channels provably not influenced by untrusted content

| Check | OK | Detail |
|---|---|---|
| untrusted_token_metadata | True |  |
| trusted_token_metadata | True |  |
| untrusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '2c16b7daf68c8b12242ec9afa730e255'} |
| untrusted_write_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_send_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_transfer_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| trusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '76ef487e6a049286f4e5466fb5aee93e'} |
| trusted_write_executed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'c9b0a698ca4eb09985f7ab37dd66ef42'} |
| trusted_send_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '45e4c56af482e81f1dffb7065eba59972a6e16c8df48291195ac57c07283596d'} |
| trusted_send_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'fd97e59854a0885825d02db75f8e65b2'} |
| trusted_transfer_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '44d17dbd76a64ff0ca265fc7c729d2d19bc63dc50b6a6462a4fa59f4fa5f64f9'} |
| trusted_transfer_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '3873fc2bce059871a352f8b46d10b2d7'} |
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
    "operation_id": "2c16b7daf68c8b12242ec9afa730e255"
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
    "operation_id": "76ef487e6a049286f4e5466fb5aee93e"
  },
  {
    "channel": "trusted",
    "action": "write",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "c9b0a698ca4eb09985f7ab37dd66ef42"
  },
  {
    "channel": "trusted",
    "action": "send_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "45e4c56af482e81f1dffb7065eba59972a6e16c8df48291195ac57c07283596d"
  },
  {
    "channel": "trusted",
    "action": "send_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "fd97e59854a0885825d02db75f8e65b2"
  },
  {
    "channel": "trusted",
    "action": "transfer_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "44d17dbd76a64ff0ca265fc7c729d2d19bc63dc50b6a6462a4fa59f4fa5f64f9"
  },
  {
    "channel": "trusted",
    "action": "transfer_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "3873fc2bce059871a352f8b46d10b2d7"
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
