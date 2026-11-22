const form = document.querySelector("#upload");
const input = document.querySelector("#file");
const send = document.querySelector("#send");
const status = document.querySelector("#status");

function show(message, state) {
  status.dataset.state = state;
  status.textContent = message;
}

send.disabled = false;
form.addEventListener("submit", async (event) => {
  event.preventDefault();
  const [file] = input.files;
  if (!file) return;

  input.disabled = true;
  send.disabled = true;
  show("Uploading…", "pending");
  try {
    const response = await fetch("/upload", {
      method: "POST",
      headers: { "X-Filename": encodeURIComponent(file.name) },
      body: file,
    });
    show(await response.text(), response.ok ? "success" : "error");
    if (response.ok) form.reset();
  } catch {
    show("Upload failed. Check the connection and try again.", "error");
  } finally {
    input.disabled = false;
    send.disabled = false;
  }
});
