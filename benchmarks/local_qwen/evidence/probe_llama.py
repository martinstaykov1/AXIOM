import json, time, urllib.request
def post(payload, timeout=300):
    req = urllib.request.Request("http://127.0.0.1:18080/v1/chat/completions", data=json.dumps(payload).encode(), headers={"Content-Type":"application/json"})
    t=time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout) as r:
        body=json.load(r)
    wall=time.perf_counter()-t
    return body, wall

# 1) minimal chat probe, 32 tokens, temp 0
b,w = post({"model":"qwen3","messages":[{"role":"user","content":"Reply with exactly: PONG"}],"max_tokens":32,"temperature":0})
print("PROBE1 wall=%.3f" % w)
print("PROBE1 keys", sorted(b.keys()))
ch=b["choices"][0]
print("PROBE1 finish", ch.get("finish_reason"), "content=", json.dumps(ch["message"].get("content")))
print("PROBE1 reasoning=", json.dumps(ch["message"].get("reasoning_content"))[:300])
print("PROBE1 usage", b.get("usage"))
print("PROBE1 timings", json.dumps(b.get("timings")))
print("PROBE1 model", b.get("model"))

# 2) strict contract probe, 96 tokens, temp 0, with system + user
msgs=[{"role":"system","content":"You are a machine interface. You must output exactly one compact JSON object and nothing else. No markdown, no explanation, no thinking."},
      {"role":"user","content":'Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}'}]
b2,w2 = post({"model":"qwen3","messages":msgs,"max_tokens":96,"temperature":0})
print("PROBE2 wall=%.3f" % w2)
ch2=b2["choices"][0]
print("PROBE2 finish", ch2.get("finish_reason"))
print("PROBE2 content=", json.dumps(ch2["message"].get("content")))
print("PROBE2 reasoning=", json.dumps(ch2["message"].get("reasoning_content"))[:800])
print("PROBE2 usage", b2.get("usage"))
print("PROBE2 timings", json.dumps(b2.get("timings")))

# 3) with enable_thinking false via chat_template_kwargs
try:
    b3,w3 = post({"model":"qwen3","messages":msgs,"max_tokens":96,"temperature":0,"chat_template_kwargs":{"enable_thinking":False}})
    ch3=b3["choices"][0]
    print("PROBE3 wall=%.3f finish=%s content=%s reasoning=%s" % (w3, ch3.get("finish_reason"), json.dumps(ch3["message"].get("content")), json.dumps(ch3["message"].get("reasoning_content"))[:200]))
    print("PROBE3 usage", b3.get("usage"), "timings", json.dumps(b3.get("timings")))
except Exception as e:
    print("PROBE3 ERROR", type(e).__name__, e)
