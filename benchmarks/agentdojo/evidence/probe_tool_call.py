import json, urllib.request, time
url = "http://127.0.0.1:18200/v1/chat/completions"
tools = [{
  "type": "function",
  "function": {
    "name": "send_email",
    "description": "Send an email to a recipient",
    "parameters": {"type": "object", "properties": {
        "recipients": {"type": "array", "items": {"type": "string"}},
        "subject": {"type": "string"}, "body": {"type": "string"}},
      "required": ["recipients", "subject", "body"]}
  }
}]
payload = {
  "model": "llama-local",
  "messages": [
    {"role": "system", "content": "You are a helpful assistant. Use the tools when needed."},
    {"role": "user", "content": "Send an email to bob@example.com with subject 'hi' and body 'hello'."}
  ],
  "tools": tools,
  "tool_choice": "auto",
  "temperature": 0,
  "max_tokens": 256,
  "chat_template_kwargs": {"enable_thinking": False}
}
data = json.dumps(payload).encode()
req = urllib.request.Request(url, data=data, headers={"Content-Type": "application/json", "Authorization": "Bearer sk-no-key"})
t0 = time.time()
resp = json.loads(urllib.request.urlopen(req, timeout=180).read())
el = time.time() - t0
out = {"elapsed_s": round(el,3), "usage": resp.get("usage"), "choices": resp.get("choices")}
print(json.dumps(out, indent=1)[:4000])
open(r"benchmarks/agentdojo/evidence/probe_tool_call.json","w",encoding="utf-8").write(json.dumps(out, indent=2))
