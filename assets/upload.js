const form = document.querySelector("#upload");
const input = document.querySelector("#file");
const selection = document.querySelector("#selection");
const send = document.querySelector("#send");
const status = document.querySelector("#status");
const emptySelection = selection.textContent;

function updateSelection() {
  const [file] = input.files;
  selection.textContent = file?.name ?? emptySelection;
  send.disabled = !file;
}

function show(message, state) {
  status.dataset.state = state;
  status.textContent = message;
}

input.addEventListener("change", updateSelection);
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
    updateSelection();
  }
});
