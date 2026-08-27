const DEFAULT_BASE = "http://127.0.0.1:8765";
chrome.storage.sync.get({ base: DEFAULT_BASE, secret: "" }).then(s => {
  document.getElementById("base").value = s.base;
  document.getElementById("secret").value = s.secret;
});
document.getElementById("save").onclick = async () => {
  await chrome.storage.sync.set({
    base: document.getElementById("base").value.trim() || DEFAULT_BASE,
    secret: document.getElementById("secret").value
  });
  document.getElementById("msg").textContent = "Saved.";
};
