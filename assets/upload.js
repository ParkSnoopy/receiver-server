const form = document.querySelector("#upload");
const input = document.querySelector("#file");
const selection = document.querySelector("#selection");
const send = document.querySelector("#send");
const status = document.querySelector("#status");
const progress = document.querySelector("#progress");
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
form.addEventListener("submit", (event) => {
  event.preventDefault();
  const [file] = input.files;
  if (!file || input.disabled) return;

  input.disabled = true;
  send.disabled = true;
  progress.value = 0;
  progress.hidden = false;
  show("Uploading…", "pending");
  const request = new XMLHttpRequest();
  request.upload.addEventListener("progress", (event) => {
    const total = event.lengthComputable ? event.total : file.size;
    if (total > 0) {
      progress.value = Math.min(100, (event.loaded / total) * 100);
    }
  });
  request.upload.addEventListener("load", () => {
    progress.value = 100;
    show("Waiting for server confirmation…", "pending");
  });
  request.addEventListener("load", () => {
    const ok = request.status >= 200 && request.status < 300;
    progress.hidden = !ok;
    if (ok) {
      progress.value = 100;
      form.reset();
    }
    show(request.responseText, ok ? "success" : "error");
  });
  function failed() {
    progress.hidden = true;
    show("Upload failed. Check the connection and try again.", "error");
  }
  request.addEventListener("error", failed);
  request.addEventListener("abort", failed);
  request.addEventListener("timeout", failed);
  request.addEventListener("loadend", () => {
    input.disabled = false;
    updateSelection();
  });
  try {
    request.open("POST", "/upload");
    request.setRequestHeader("X-Filename", encodeURIComponent(file.name));
    request.send(file);
  } catch {
    failed();
    input.disabled = false;
    updateSelection();
  }
});
