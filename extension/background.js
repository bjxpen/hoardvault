// Default MUST be 127.0.0.1, not localhost (IPv6 ::1 caveat on Windows).
const DEFAULT_BASE = "http://127.0.0.1:8765";

async function settings() {
  const s = await chrome.storage.sync.get({
    base: DEFAULT_BASE,
    secret: ""
  });
  return s;
}

async function ingest(urls, source) {
  const { base, secret } = await settings();
  const headers = { "content-type": "application/json" };
  if (secret) headers["x-hoardvault-secret"] = secret;
  const res = await fetch(`${base.replace(/\/$/, "")}/api/ingest`, {
    method: "POST",
    headers,
    body: JSON.stringify({ urls, source: source || "extension" })
  });
  if (!res.ok) {
    const t = await res.text();
    throw new Error(t || res.statusText);
  }
  return res.json();
}

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  (async () => {
    try {
      if (msg.type === "ingest") {
        const out = await ingest(msg.urls, msg.source);
        sendResponse({ ok: true, out });
      }
    } catch (e) {
      sendResponse({ ok: false, error: String(e) });
    }
  })();
  return true;
});

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "hv-link",
    title: "Send link to HoardVault",
    contexts: ["link"]
  });
  chrome.contextMenus.create({
    id: "hv-page",
    title: "Send this page to HoardVault",
    contexts: ["page"]
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  try {
    if (info.menuItemId === "hv-link" && info.linkUrl) {
      await ingest([info.linkUrl], "extension-link");
    } else if (tab && tab.url) {
      await ingest([tab.url], "extension-page");
    }
  } catch (e) {
    console.error(e);
  }
});
