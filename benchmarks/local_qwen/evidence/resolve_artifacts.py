import json, sys, urllib.request

def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "axiom-local-qwen-validation/1.0"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)

m = get("https://huggingface.co/api/models/Qwen/Qwen3-4B-GGUF")
print("MODEL_ID", m.get("id"))
print("SHA", m.get("sha"))
print("LAST_MODIFIED", m.get("lastModified"))
sib = [s["rfilename"] for s in m.get("siblings", [])]
print("SIBLINGS", json.dumps(sib, indent=0))
g = get("https://api.github.com/repos/ggml-org/llama.cpp/releases/latest")
print("LLAMA_TAG", g.get("tag_name"))
print("LLAMA_PUBLISHED", g.get("published_at"))
for a in g.get("assets", []):
    print("ASSET", a["name"], a["size"], a["browser_download_url"])
