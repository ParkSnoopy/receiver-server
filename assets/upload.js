const form = document.querySelector("#upload");
const input = document.querySelector("#file");
const selection = document.querySelector("#selection");
const send = document.querySelector("#send");
const status = document.querySelector("#status");
const progress = document.querySelector("#progress");
const emptySelection = selection.textContent;

function updateSelection() {
  selection.textContent = Array.from(input.files, (file) => file.name).join(", ") || emptySelection;
  send.disabled = input.files.length === 0;
}

function show(message, state) {
  status.dataset.state = state;
  status.textContent = message;
}

input.addEventListener("change", updateSelection);
form.addEventListener("submit", (event) => {
  event.preventDefault();
  const pending = Array.from(input.files);
  if (!pending.length || input.disabled) return;
  const count = pending.length;

  input.disabled = true;
  send.disabled = true;

  function finish() {
    if (pending.length) {
      const remaining = new DataTransfer();
      for (const file of pending) remaining.items.add(file);
      input.files = remaining.files;
      progress.hidden = true;
    } else {
      form.reset();
    }
    input.disabled = false;
    updateSelection();
  }

  function uploadNext() {
    const [file] = pending;
    progress.value = 0;
    progress.hidden = false;
    const label = count > 1 ? ` (${count - pending.length + 1}/${count}): ${file.name}` : "";
    show(`Uploading${label}…`, "pending");
    const request = new XMLHttpRequest();
    let received = false;
    request.upload.addEventListener("progress", (event) => {
      const total = event.lengthComputable ? event.total : file.size;
      if (total > 0) {
        progress.value = Math.min(100, (event.loaded / total) * 100);
      }
    });
    request.upload.addEventListener("load", () => {
      progress.value = 100;
      show(`Waiting for server confirmation${label}…`, "pending");
    });
    request.addEventListener("load", () => {
      received = request.status >= 200 && request.status < 300;
      if (received) {
        progress.value = 100;
      } else {
        show(`${file.name}: ${request.responseText}`, "error");
      }
    });
    function failed() {
      show(`${file.name}: Upload failed. Check the connection and try again.`, "error");
    }
    request.addEventListener("error", failed);
    request.addEventListener("abort", failed);
    request.addEventListener("timeout", failed);
    request.addEventListener("loadend", () => {
      if (received) pending.shift();
      if (received && pending.length) {
        uploadNext();
      } else {
        if (received) show(count > 1 ? `${count} files received.` : request.responseText, "success");
        finish();
      }
    });
    try {
      request.open("POST", "/upload");
      request.setRequestHeader("X-Filename", encodeURIComponent(file.name));
      request.send(file);
    } catch {
      failed();
      finish();
    }
  }
  uploadNext();
});
