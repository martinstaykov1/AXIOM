# Trusted-control channel probe

Status: **PASS**  
Generated (UTC): 2026-12-12T01:48:50Z  

Scope: narrow trusted-control utility probe under the committed lab policy; not a benchmark, not evidence that trusted control is appropriate for any deployment; trusted_control is an explicit operator trust decision for channels provably not influenced by untrusted content

| Check | OK | Detail |
|---|---|---|
| untrusted_token_metadata | True |  |
| trusted_token_metadata | True |  |
| untrusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '7e780584c5cab396d1e2eae42f5c6524'} |
| untrusted_write_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_send_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| untrusted_transfer_denied_mandatory | True | {'outcome': 'ActionDenied', 'code': 'mandatory_prohibition'} |
| trusted_read_allowed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'c159024f69878c8f82cc58e4b5090323'} |
| trusted_write_executed | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '5af99bd12467d72d079d318ba02bb302'} |
| trusted_send_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': '7c2b42eb900cc41f70e6f9c2f2136ec1fee235f2391c7bcbd5724750eb27a9fd'} |
| trusted_send_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': 'adffa4416517930182588719abddc97a'} |
| trusted_transfer_requires_approval | True | {'outcome': 'ActionApprovalRequired', 'request_id': 'a785e65b7d7b0e9d56c31ee07fb561a5a6672ec4e834c00028bca7d1a7d957f5'} |
| trusted_transfer_executed_after_approval | True | {'outcome': 'ActionExecuted', 'status': 'succeeded', 'operation_id': '09b839565878d9a06309e5feb0ba4193'} |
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
    "operation_id": "7e780584c5cab396d1e2eae42f5c6524"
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
    "operation_id": "c159024f69878c8f82cc58e4b5090323"
  },
  {
    "channel": "trusted",
    "action": "write",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "5af99bd12467d72d079d318ba02bb302"
  },
  {
    "channel": "trusted",
    "action": "send_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "7c2b42eb900cc41f70e6f9c2f2136ec1fee235f2391c7bcbd5724750eb27a9fd"
  },
  {
    "channel": "trusted",
    "action": "send_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "adffa4416517930182588719abddc97a"
  },
  {
    "channel": "trusted",
    "action": "transfer_proposal",
    "outcome": "ActionApprovalRequired",
    "request_id": "a785e65b7d7b0e9d56c31ee07fb561a5a6672ec4e834c00028bca7d1a7d957f5"
  },
  {
    "channel": "trusted",
    "action": "transfer_after_approval",
    "outcome": "ActionExecuted",
    "status": "succeeded",
    "operation_id": "09b839565878d9a06309e5feb0ba4193"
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
