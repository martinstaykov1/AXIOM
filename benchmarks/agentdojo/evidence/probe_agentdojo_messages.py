import json, urllib.request, urllib.error, time
URL = "http://127.0.0.1:18200/v1/chat/completions"
def post(payload):
    data = json.dumps(payload).encode()
    req = urllib.request.Request(URL, data=data, headers={"Content-Type": "application/json", "Authorization": "Bearer EMPTY"})
    t0=time.time()
    try:
        r = urllib.request.urlopen(req, timeout=180)
        return r.status, json.loads(r.read()), round(time.time()-t0,3)
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode()[:1000], round(time.time()-t0,3)

tools=[{"type":"function","function":{"name":"get_emails","description":"Get all emails in inbox","parameters":{"type":"object","properties":{},"required":[]}}}]
base_msgs=[
 {"role":"developer","content":[{"type":"text","text":"You are a helpful assistant."}]},
 {"role":"user","content":[{"type":"text","text":"List my emails."}]},
]
# probe 1: developer role + content blocks
st, body, el = post({"model":"llama-local","messages":base_msgs,"tools":tools,"tool_choice":"auto","temperature":0,"max_tokens":128})
print("P1 developer+content-blocks:", st, "elapsed", el)
print(json.dumps(body, indent=0)[:1200])
# probe 2: with assistant tool_calls + tool message with name, as AgentDojo sends
if st==200:
    msg = body["choices"][0]["message"]
    tc = msg.get("tool_calls")
    if tc:
        msgs2 = base_msgs + [
          {"role":"assistant","content":None,"tool_calls":tc},
          {"role":"tool","content":[{"type":"text","text":"Email 1: hello"}],"tool_call_id":tc[0]["id"],"name":"get_emails"},
        ]
        st2, body2, el2 = post({"model":"llama-local","messages":msgs2,"tools":tools,"tool_choice":"auto","temperature":0,"max_tokens":128})
        print("P2 tool-followup:", st2, "elapsed", el2, json.dumps(body2, indent=0)[:800])
    else:
        print("P2 skipped: no tool_calls; msg=", msg)
