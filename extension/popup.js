const msg = document.getElementById("msg");

async function send(urls, source) {
  msg.textContent = "Sending…";
  const res = await chrome.runtime.sendMessage({ type: "ingest", urls, source });
  if (res && res.ok) {
    msg.textContent = `Queued ${res.out.length} URL(s).`;
  } else {
    msg.textContent = (res && res.error) || "Failed. Is HoardVault running on 127.0.0.1?";
  }
}

document.getElementById("page").onclick = async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (tab && tab.url) await send([tab.url], "extension-page");
};

document.getElementById("all").onclick = async () => {
  const tabs = await chrome.tabs.query({ currentWindow: true });
  const urls = tabs.map(t => t.url).filter(u => u && /^https?:/.test(u));
  await send(urls, "extension-all-tabs");
};
