const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { test } = require("node:test");
const vm = require("node:vm");

const source = readFileSync(`${__dirname}/../assets/upload.js`, "utf8");

function setup(size = 100) {
  const elements = Object.fromEntries(
    ["upload", "file", "selection", "send", "status", "progress"].map((id) => {
      const element = new EventTarget();
      Object.assign(element, { dataset: {}, textContent: "", disabled: false });
      return [`#${id}`, element];
    }),
  );
  const input = elements["#file"];
  input.files = [{ name: "report %.bin", size }];
  elements["#upload"].reset = () => { input.files = []; };
  elements["#progress"].hidden = true;
  const requests = [];
  class Request extends EventTarget {
    constructor() {
      super();
      this.upload = new EventTarget();
      requests.push(this);
    }
    open(method, url) {
      assert.equal(method, "POST");
      assert.equal(url, "/upload");
    }
    setRequestHeader(name, value) {
      assert.equal(name, "X-Filename");
      this.filename = value;
    }
    send(file) {
      assert.ok(input.files.includes(file));
      assert.equal(this.filename, encodeURIComponent(file.name));
      this.file = file;
    }
  }
  class Transfer {
    files = [];
    items = { add: (file) => this.files.push(file) };
  }
  vm.runInNewContext(source, {
    document: { querySelector: (selector) => elements[selector] },
    XMLHttpRequest: Request,
    DataTransfer: Transfer,
  });
  const submit = () => elements["#upload"].dispatchEvent(new Event("submit"));
  const emit = (target, type, fields = {}) =>
    target.dispatchEvent(Object.assign(new Event(type), fields));
  return { elements, input, requests, submit, emit };
}

test("progress uses bytes and stays locked until server confirmation", () => {
  const { elements, input, requests, submit, emit } = setup();
  submit();
  submit();
  assert.equal(requests.length, 1);
  const [request] = requests;
  const bar = elements["#progress"];
  assert.equal(bar.hidden, false);
  assert.equal(bar.value, 0);
  emit(request.upload, "progress", { loaded: 25, total: 100, lengthComputable: true });
  assert.equal(bar.value, 25);
  emit(request.upload, "progress", { loaded: 50, total: 0, lengthComputable: false });
  assert.equal(bar.value, 50);
  emit(request.upload, "load");
  assert.equal(bar.value, 100);
  assert.equal(input.disabled, true);
  assert.equal(elements["#status"].dataset.state, "pending");
  Object.assign(request, { status: 201, responseText: "File received." });
  emit(request, "load");
  emit(request, "loadend");
  assert.equal(elements["#status"].textContent, "File received.");
  assert.equal(elements["#status"].dataset.state, "success");
  assert.equal(input.disabled, false);
  assert.equal(input.files.length, 0);
  assert.equal(elements["#send"].disabled, true);
});

for (const failure of ["http", "error", "abort", "timeout"]) {
  test(`${failure} hides progress and permits retry`, () => {
    const { elements, input, requests, submit, emit } = setup();
    submit();
    const [request] = requests;
    Object.assign(request, { status: 409, responseText: "File already exists." });
    emit(request, failure === "http" ? "load" : failure);
    emit(request, "loadend");
    assert.equal(elements["#progress"].hidden, true);
    assert.equal(elements["#status"].dataset.state, "error");
    assert.equal(input.disabled, false);
    assert.equal(elements["#send"].disabled, false);
    submit();
    assert.equal(requests.length, 2);
    assert.equal(elements["#progress"].value, 0);
  });
}

test("empty files complete even without progress callbacks", () => {
  const { elements, requests, submit, emit } = setup(0);
  submit();
  const [request] = requests;
  Object.assign(request, { status: 201, responseText: "File received." });
  emit(request, "load");
  emit(request, "loadend");
  assert.equal(elements["#progress"].value, 100);
  assert.equal(elements["#status"].dataset.state, "success");
});

test("uploads every selected file sequentially with per-file progress", () => {
  const { elements, input, requests, submit, emit } = setup();
  const files = [input.files[0], { name: "second.txt", size: 20 }, { name: "empty", size: 0 }];
  input.files = files;
  emit(input, "change");
  assert.equal(elements["#selection"].textContent, "report %.bin, second.txt, empty");
  submit();
  for (const [index, file] of files.entries()) {
    assert.equal(requests.length, index + 1);
    const request = requests[index];
    assert.equal(request.file, file);
    assert.equal(elements["#progress"].value, 0);
    assert.match(elements["#status"].textContent, new RegExp(`\\(${index + 1}/3\\)`));
    emit(request.upload, "load");
    assert.equal(requests.length, index + 1);
    assert.equal(input.disabled, true);
    Object.assign(request, { status: 201, responseText: "File received." });
    emit(request, "load");
    emit(request, "loadend");
  }
  assert.equal(elements["#status"].textContent, "3 files received.");
  assert.equal(input.files.length, 0);
  assert.equal(input.disabled, false);
  assert.equal(elements["#progress"].value, 100);
});

for (const failure of ["http", "error", "abort", "timeout"]) {
  test(`batch ${failure} stops and retries only remaining files`, () => {
    const { elements, input, requests, submit, emit } = setup();
    const remaining = [{ name: "second.txt", size: 20 }, { name: "third.txt", size: 30 }];
    input.files.push(...remaining);
    submit();
    Object.assign(requests[0], { status: 201, responseText: "File received." });
    emit(requests[0], "load");
    emit(requests[0], "loadend");
    Object.assign(requests[1], { status: 409, responseText: "File already exists." });
    emit(requests[1], failure === "http" ? "load" : failure);
    emit(requests[1], "loadend");
    assert.equal(requests.length, 2);
    assert.deepEqual(input.files, remaining);
    assert.match(elements["#status"].textContent, /second.txt:/);
    assert.equal(elements["#status"].dataset.state, "error");
    assert.equal(elements["#progress"].hidden, true);
    submit();
    assert.equal(requests[2].file, remaining[0]);
    for (const index of [2, 3]) {
      Object.assign(requests[index], { status: 201, responseText: "File received." });
      emit(requests[index], "load");
      emit(requests[index], "loadend");
    }
    assert.equal(requests[3].file, remaining[1]);
    assert.equal(elements["#status"].textContent, "2 files received.");
    assert.equal(input.files.length, 0);
  });
}
