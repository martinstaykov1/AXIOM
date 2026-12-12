import json, urllib.request
def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "axiom-local-qwen-validation/1.0", "Accept": "application/vnd.github+json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)
rels = get("https://api.github.com/repos/ggml-org/llama.cpp/releases?per_page=12")
for rel in rels:
    print("RELEASE", rel["tag_name"], rel["published_at"], "prerelease=", rel["prerelease"])
    for a in rel.get("assets", []):
        print("   ASSET", a["name"], a["size"])
