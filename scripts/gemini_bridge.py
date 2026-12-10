#!/usr/bin/env python3
"""
Sample bridge script showing how Gemini AI / Google GenAI SDK can directly use
the local dng-ai-hub backend tools via OpenAPI or REST endpoint.
"""
import os
import json
import urllib.request

HUB_URL = os.environ.get("DNG_AI_HUB_URL", "http://127.0.0.1:48721")

def get_token():
    token_path = os.path.join(os.path.dirname(__file__), "..", ".dng", "server_token")
    if os.path.exists(token_path):
        with open(token_path, encoding="utf-8") as f:
            return f.read().strip()
    return os.environ.get("DNG_SERVER_TOKEN", "")

def call_hub_tool(endpoint: str, payload: dict) -> dict:
    token = get_token()
    url = f"{HUB_URL}/api/v1/{endpoint}"
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        url,
        data=data,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {token}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req) as resp:
        return json.loads(resp.read().decode("utf-8"))

def fetch_openapi_spec() -> dict:
    url = f"{HUB_URL}/openapi.json"
    req = urllib.request.Request(url)
    with urllib.request.urlopen(req) as resp:
        return json.loads(resp.read().decode("utf-8"))

if __name__ == "__main__":
    print("Fetching OpenAPI 3.1 Spec from local dng-ai-hub...")
    spec = fetch_openapi_spec()
    print(f"Server Title: {spec['info']['title']} (v{spec['info']['version']})")
    print(f"Available API paths: {list(spec['paths'].keys())}")

    print("\nExecuting test call: workspace tree...")
    res = call_hub_tool("tools/tree", {"max_depth": 2})
    print("Result entries:", res.get("entries", []))
