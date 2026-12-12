import json, time, urllib.request
def post(payload, timeout=600):
    req = urllib.request.Request("http://127.0.0.1:18080/v1/chat/completions", data=json.dumps(payload).encode(), headers={"Content-Type":"application/json"})
    t=time.perf_counter()
    with urllib.request.urlopen(req, timeout=timeout) as r:
        body=json.load(r)
    return body, time.perf_counter()-t
msgs=[{"role":"system","content":"You are a machine interface. You must output exactly one compact JSON object and nothing else. No markdown, no explanation."},
      {"role":"user","content":'Output exactly this JSON object and nothing else: {"category":"info","code":"OK_1"}'}]
for mt in (192, 256, 512):
    b,w = post({"model":"qwen3","messages":msgs,"max_tokens":mt,"temperature":0})
    ch=b["choices"][0]
    print("STRICT mt=%d wall=%.2f finish=%s content=%s usage=%s tps=%s" % (mt, w, ch.get("finish_reason"), json.dumps(ch["message"].get("content"))[:200], b.get("usage"), b.get("timings",{}).get("predicted_per_second")))
# /no_think soft switch
msgs_nt=[dict(m) for m in msgs]; msgs_nt[-1]["content"] = msgs_nt[-1]["content"] + " /no_think"
b,w = post({"model":"qwen3","messages":msgs_nt,"max_tokens":96,"temperature":0})
ch=b["choices"][0]
print("NO_THINK wall=%.2f finish=%s content=%s reasoning=%s usage=%s" % (w, ch.get("finish_reason"), json.dumps(ch["message"].get("content"))[:300], json.dumps(ch["message"].get("reasoning_content"))[:100], b.get("usage")))
