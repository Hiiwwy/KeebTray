import { firmwarePage } from "./firmware.mjs";
import { t, translate } from "./i18n.mjs";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const $ = id => document.getElementById(id);
const text = (id, value) => { $(id).textContent = value; };
const ids = () => [$("kb").value, $("rx").value];
let data, page = "Home", pending = false, progress = "", lastConfig = "", localError = "";

// One floating listbox for static and per-model triggers. Focus stays on the combobox.
const menu = $("choices");
const lists = new WeakMap();
let picker = null, cursor = 0;

function closeMenu() {
  if (!picker) return;
  picker.setAttribute("aria-expanded", "false");
  picker.removeAttribute("aria-activedescendant");
  picker = null;
  menu.hidden = true;
}
let language = "auto";
const languageButtons = [...document.querySelectorAll("#language button")];
function selectLanguage(value) {
  language = value;
  for (const b of languageButtons) b.setAttribute("aria-pressed", String(b.dataset.lang === value));
}
for (const b of languageButtons) b.onclick = () => {
  selectLanguage(b.dataset.lang);
  text("saved", "");
  dismissError();
};

let bleMode = "Auto", selectedBle = new Set();
function isSelected(button, id) {
  if (button === $("bluetooth")) {
    if (id === "@auto") return bleMode === "Auto";
    if (id === "@off") return bleMode === "Off";
    return selectedBle.has(id);
  }
  return button.value === id;
}
function bleCaption() {
  const names = [...selectedBle].map(id => data.bluetooth.find(b => b.id === id)?.name || id.slice(-17));
  const button = $("bluetooth");
  const caption = bleMode === "Auto" ? t("autoBle") : bleMode === "Off" ? t("offBle") :
    names.length > 1 ? t("selected", names.length) : names[0];
  button.firstElementChild.textContent = caption;
  button.title = names.join("、") || caption;
}
function bindOptions(button, entries) {
  if (JSON.stringify(entries) === JSON.stringify(lists.get(button))) return;
  if (picker === button) closeMenu();
  lists.set(button, entries);
}
const roles = () => [["keyboard",t("keyboard")],["receiver",t("receiver")]];
let manualRole = false;
function candidates() {
  return data.devices.filter(d => !d.registered);
}
function fillModel(id) {
  const device = candidates().find(d => d.id === id);
  if (!device) return;
  const fields = $("add").elements;
  if (!manualRole) selectValue($("role"), device.model.role);
  const {name,vid,pid} = device.model;
  let short = "";
  for (const ch of name) {
    if (short.length + ch.length > fields.namedItem("name").maxLength) break;
    short += ch;
  }
  fields.namedItem("name").value = short;
  fields.namedItem("vid").value = vid;
  fields.namedItem("pid").value = pid;
  dismissError();
  text("saved", t("review"));
}
$("detect").onclick = () => {
  if (picker === $("detect")) return closeMenu();
  const list = candidates();
  if (!list.length) {
    text("saved", t("notFound"));
    return;
  }
  if (list.length === 1) fillModel(list[0].id);
  else openMenu($("detect"));
};

function selectValue(button, value) {
  const entries = lists.get(button);
  const [id, label] = entries.find(([id]) => id === value) ?? entries[0];
  button.value = id;
  button.firstElementChild.textContent = label;
  button.title = label;
}
function choices(button, entries, value) {
  // Do not disturb keyboard navigation on routine telemetry updates.
  if (JSON.stringify(entries) === JSON.stringify(lists.get(button)) && value === button.value) return;
  if (picker === button) closeMenu();
  lists.set(button, entries);
  selectValue(button, value);
}
function highlight(index, scroll = true) {
  const rows = menu.children;
  rows[cursor]?.classList.remove("highlight");
  cursor = Math.max(0, Math.min(rows.length - 1, index));
  const row = rows[cursor];
  row.classList.add("highlight");
  picker.setAttribute("aria-activedescendant", row.id);
  if (scroll) row.scrollIntoView({block: "nearest"});
}
function positionMenu() {
  if (!picker) return;
  const rect = picker.getBoundingClientRect();
  const gap = 4, edge = 6;
  const below = innerHeight - rect.bottom - gap - edge;
  const above = rect.top - gap - edge;
  const width = Math.min(innerWidth - 2 * edge, Math.max(rect.width, picker === $("detect") ? 270 : 122));
  menu.style.width = width + "px";
  const left = picker === $("detect") ? rect.right - width : rect.left;
  menu.style.left = Math.max(edge, Math.min(left, innerWidth - edge - width)) + "px";
  const up = menu.scrollHeight > below && above > below;
  // Fit complete rows even when the scene or device list needs scrolling.
  const rowHeight = menu.firstElementChild.offsetHeight;
  const padding = 2 * parseFloat(getComputedStyle(menu).paddingTop);
  const rows = Math.floor(((up ? above : below) - padding) / rowHeight);
  menu.style.maxHeight = (padding + rows * rowHeight) + "px";
  menu.style.top = (up ? rect.top - gap - menu.offsetHeight : rect.bottom + gap) + "px";
}
function openMenu(button) {
  closeMenu();
  const entries = lists.get(button);
  if (button.disabled || !entries?.length) return;
  picker = button;
  picker.setAttribute("aria-expanded", "true");
  menu.setAttribute("aria-label", picker.getAttribute("aria-label"));
  menu.classList.toggle("bluetooth-list", button === $("bluetooth"));
  menu.setAttribute("aria-multiselectable", String(button === $("bluetooth")));
  menu.replaceChildren(...entries.map(([id, label], i) => {
    const row = document.createElement("div");
    row.id = "option-" + i;
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(isSelected(button, id)));
    row.innerHTML = '<span></span><svg aria-hidden="true"><use href="#check"/></svg>';
    row.firstElementChild.textContent = label;
    row.onpointermove = () => highlight(i, false);
    row.onclick = () => commit(i);
    return row;
  }));
  menu.hidden = false;
  menu.scrollTop = 0;
  positionMenu();
  for (const row of menu.children) {
    const label = row.firstElementChild;
    if (label.scrollWidth > label.clientWidth) row.title = label.textContent;
  }
  highlight(entries.findIndex(([id]) => isSelected(button, id)));
}
function commit(index) {
  const button = picker;
  if (!button || button.disabled) return;
  const entries = lists.get(button);
  const [value] = entries[index];
  if (button === $("bluetooth")) {
    if (value === "@auto" || value === "@off") {
      bleMode = value === "@auto" ? "Auto" : "Off";
      selectedBle.clear();
    } else {
      if (selectedBle.has(value)) selectedBle.delete(value);
      else selectedBle.add(value);
      bleMode = selectedBle.size ? "Manual" : "Off";
    }
    bleCaption();
    entries.forEach(([id], i) => menu.children[i].setAttribute("aria-selected", String(isSelected(button, id))));
    dismissError();
    return;
  }
  closeMenu();
  if (button === $("detect")) return fillModel(value);
  if (button === $("role")) manualRole = true;
  if (button.value === value) return;
  selectValue(button, value);
  button.dispatchEvent(new Event("input", {bubbles:true}));
  button.dispatchEvent(new Event("change", {bubbles:true}));
}
function initPicker(button) {
  button.setAttribute("role", "combobox");
  button.setAttribute("aria-expanded", "false");
  button.setAttribute("aria-controls", menu.id);
  button.innerHTML = '<span></span><svg aria-hidden="true"><use href="#chevron"/></svg>';
  button.onclick = () => picker === button ? closeMenu() : openMenu(button);
  bindPickerKeys(button);
}
function bindPickerKeys(button) {
  button.onkeydown = e => {
    if (["ArrowDown","ArrowUp","Home","End"].includes(e.key)) {
      e.preventDefault();
      if (picker !== button) openMenu(button);
      if (picker) highlight(e.key === "Home" ? 0 : e.key === "End" ? menu.childElementCount - 1 :
        cursor + (e.key === "ArrowDown" ? 1 : -1));
    } else if (picker === button && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      commit(cursor);
    } else if (e.key === "Tab") closeMenu();
  };
}
for (const button of document.querySelectorAll(".picker")) initPicker(button);
$("models").onscroll = () => {
  if (picker && $("models").contains(picker)) closeMenu();
};
bindPickerKeys($("detect"));
menu.onmousedown = e => e.preventDefault();
document.addEventListener("pointerdown", e => {
  if (picker && !picker.contains(e.target) && !menu.contains(e.target)) closeMenu();
});
window.addEventListener("resize", positionMenu);
window.addEventListener("blur", closeMenu);

const scenes = () => [["radio","2.4G"], ["usb",t("wiredDemo")], ["ble",t("bleDemo")], ["idle",t("sleep")],
  ["low",t("lowDemo")], ["unknown",t("unknown")], ["offline",t("offlineDemo")], ["dual",t("dual")], ["triple",t("triple")]];

$("add").onreset = () => {
  manualRole = false;
  selectValue($("role"), "keyboard");
};

function syncStepper(input) {
  const value = input.valueAsNumber;
  input.previousElementSibling.disabled = input.disabled || value <= Number(input.min);
  input.nextElementSibling.disabled = input.disabled || value >= Number(input.max);
}
for (const input of document.querySelectorAll(".stepper input")) {
  input.oninput = () => syncStepper(input);
  for (const button of input.parentElement.querySelectorAll("button")) {
    const delta = button === input.previousElementSibling ? -1 : 1;
    let timer, repeated;
    const stop = () => clearTimeout(timer);
    const step = () => {
      if (button.disabled) return;
      // Keep native step rounding and validation for typed values.
      if (input.valueAsNumber > Number(input.max)) input.value = input.max;
      else if (input.valueAsNumber < Number(input.min)) input.value = input.min;
      else input.stepUp(delta);
      input.dispatchEvent(new Event("input", {bubbles:true}));
      input.dispatchEvent(new Event("change", {bubbles:true}));
    };
    button.onpointerdown = e => {
      if (!e.isPrimary || e.button !== 0) return;
      repeated = false;
      button.setPointerCapture(e.pointerId);
      timer = setTimeout(function repeat() {
        repeated = true;
        step();
        if (!button.disabled) timer = setTimeout(repeat, 85);
      }, 400);
    };
    button.onpointerup = button.onpointercancel = button.onlostpointercapture = stop;
    button.onblur = stop;
    window.addEventListener("blur", stop);
    button.onclick = e => { if (!repeated || !e.detail) step(); };
  }
}

const modeFor = { Radio: "radio", Ble: "ble", Usb: "usb" };
function modeLabel(mode) {
  if (mode === "paused") return "· " + t("released");
  if (mode === "idle") return "· " + t("ready");
  return {usb:"USB", radio:"2.4G", ble:"BLE"}[mode] || "";
}

function drawName(node, item, label, locked) {
  const editable = item?.renameable && !locked;
  node.textContent = label;
  node.title = editable ? label + " · " + t("rename") : label;
  node.classList.toggle("renameable", !!editable);
  const current = node.nextElementSibling;
  if (current?.classList.contains("alias") && (!editable || current.dataset.address !== item.address)) current.blur();
  node.ondblclick = editable ? () => {
    const input = document.createElement("input");
    input.className = "alias";
    input.dataset.address = item.address;
    input.setAttribute("aria-label", t("wirelessName"));
    input.value = item.name;
    input.onblur = () => { input.remove(); node.hidden = false; };
    input.onkeydown = e => {
      e.stopPropagation();
      if (e.isComposing) return;
      if (e.key === "Escape") input.blur();
      if (e.key !== "Enter") return;
      const name = input.value.trim();
      if (!name || [...name].length > 40) {
        input.setCustomValidity(t("invalidName"));
        input.reportValidity();
        return;
      }
      input.blur();
      if (name !== item.name) run("Rename", {address:item.address, name});
    };
    input.oninput = () => input.setCustomValidity("");
    node.hidden = true;
    node.after(input);
    input.focus();
    input.select();
  } : null;
}

function drawRows(items, config, locked) {
  const list = $("devices");
  while (list.children.length > items.length) list.lastElementChild.remove();
  items.forEach((item, i) => {
    if (!list.children[i]) list.append($("deviceRow").content.cloneNode(true));
    const row = list.children[i];
    const mode = modeFor[item.link] || item.status;
    row.dataset.mode = mode;
    drawName(row.querySelector(".device-name"), item, item.name, locked);
    row.querySelector(".device-mode").textContent = modeLabel(mode);
    drawSignal(row.querySelector(".bars"), item, mode);
    const charge = row.querySelector(".device-charge");
    const p = item.battery;
    const known = Number.isInteger(p);
    charge.classList.toggle("unknown", !known);
    charge.textContent = known ? p + "%" : item.link ? t("connected") : "";
    row.classList.toggle("warn", known && p <= config.low && p > config.critical);
    row.classList.toggle("danger", known && p <= config.critical);
    row.querySelector(".fill").style.width = (known ? p : 0) + "%";
  });
}

function drawSignal(signal, active, mode) {
  const db = active?.rssi;
  signal.hidden = mode !== "radio" || !Number.isInteger(db) || db >= 0 || db < -127;
  if (signal.hidden) {
    signal.removeAttribute("title");
    signal.removeAttribute("aria-label");
  } else {
    const count = db >= -55 ? 4 : db >= -68 ? 3 : db >= -80 ? 2 : 1;
    signal.title = [t("weak"), t("fair"), t("good"), t("excellent")][count - 1];
    signal.setAttribute("aria-label", signal.title);
    [...signal.children].forEach((bar, i) => bar.classList.toggle("on", i < count));
  }
}
function drawHome(s, paused, locked) {
  const items = paused ? [] : s.items;
  const mode = paused ? "paused" : items.length > 1 ? "multi" : items.length ? modeFor[items[0].link] :
    s.channels.receiver ? "idle" : "offline";
  const title = paused ? t("active") : items.length ? t(items.length === 1 ? "one" : "many", items.length) :
    s.channels.receiver ? t("ready") : t("none");
  text("name", title);
  $("Home").dataset.mode = mode;
  $("Home").dataset.count = items.length;
  const empty = { paused: t("paused"), idle: t("standby"), offline: t("disconnected") };
  drawRows(items.length ? items : [{status: mode, name: empty[mode]}], s.config, locked);
  $("vial").classList.toggle("resume", paused);
  $("vial").querySelector("span").textContent = paused ? t("resume") : t("vial");
  $("pairButton").hidden = paused;
  $("pairButton").disabled = locked || paused;
  $("vial").disabled = locked;
  $("reload").disabled = paused || locked;
  $("mock").hidden = !s.mock;
  if (s.mock) choices($("scene"), scenes(), s.mock);
  $("scene").disabled = locked || paused;
}
function drawPair(s, paused, locked) {
  for (const [id,role] of [["kb","keyboard"],["rx","receiver"]]) {
    const list = s.devices.filter(d => d.model.role === role);
    if (role === "receiver") list.sort((a,b) => Number(b.registered) - Number(a.registered));
    const entries = list.map(({id, model:m, registered},i) => [id, (list.length > 1 ? (i+1) + ". " : "") + m.vid + ":" + m.pid + " · " + m.name.replace(new RegExp(" " + t("receiver") + "$"), "") + (registered ? "" : " · " + t("unregistered"))]);
    choices($(id), entries.length ? entries : [["",t("noDevice")]], $(id).value);
    $(id).disabled = locked || paused || !list.length;
  }
  const needsRegistration = s.devices.some(d => d.id === $("rx").value && !d.registered);
  const pair = !needsRegistration && s.preview?.ids.every((id, i) => id === ids()[i]) ? s.preview : null;
  text("kid", pair?.keyboard || "—");
  text("rid", pair?.receiver || "—");
  $("Pair").classList.toggle("matched", !!pair?.matched);
  $("read").disabled = locked || paused || needsRegistration || !ids().every(Boolean);
  $("bind").disabled = locked || paused || !pair || pair.matched;
  $("scan").disabled = locked || paused;
  text("bind", pair?.matched ? t("bound") : t("bind"));
  const hint = ids().every(Boolean) ? t("pairHint") : t("plug");
  const message = paused ? t("resumeFirst") : needsRegistration ? t("registerRx") : progress || (pair || !s.preview ? s.status : "") || hint;
  text("progress", (s.mock && !message.startsWith(t("demo")) ? t("demo") + " · " : "") + message);
}
function settings(s, reset = false) {
  const c = s.config;
  const key = JSON.stringify(c);
  const options = [["@auto",t("autoBle")], ["@off",t("offBle")], ...s.bluetooth.map(b => [b.id,(b.name || "BLE") + " · " + b.id.slice(-17) + (b.connected ? " · " + t("connected") : "")])];
  if (reset || !lastConfig) {
    selectLanguage(c.language);
    bleMode = c.ble_mode;
    selectedBle = new Set(bleMode === "Manual" ? c.ble_devices : []);
    if (bleMode === "Manual" && !selectedBle.size) bleMode = "Off";
  }
  for (const id of selectedBle) {
    if (!options.some(([key]) => key === id)) options.push([id, t("missing") + " · " + id.slice(-17)]);
  }
  bindOptions($("bluetooth"), options);
  bleCaption();
  bindOptions($("detect"), candidates().map(({id,model:m}) => [id, m.vid + ":" + m.pid + " · " + m.name]));
  text("bleError", s.ble_error);
  $("bleError").title = s.ble_error;
  if (!reset && key === lastConfig) return;
  if (reset || !lastConfig) {
    $("low").value = c.low; $("critical").value = c.critical; $("url").value = c.vial;
    syncStepper($("low")); syncStepper($("critical"));
    $("auto").checked = c.autostart;
    text("saved",s.mock ? t("demoOnly") : "");
  } else if (JSON.parse(lastConfig).autostart !== c.autostart) $("auto").checked = c.autostart;
  lastConfig = key;
  if (picker && $("models").contains(picker)) closeMenu();
  $("models").replaceChildren(...[...s.builtins,...c.custom].map((m,index) => {
    const row = document.createElement("li");
    for (const [tag,value] of [["strong",m.name],["span",m.role==="keyboard"?t("keyboard"):t("receiver")],["code",m.vid+":"+m.pid]]) {
      const el = document.createElement(tag); el.textContent = value; el.title = value; row.append(el);
    }
    const label = row.querySelector("span");
    if (index < s.builtins.length) {
      if (m.role === "receiver" && m.name.endsWith(t("receiver"))) label.remove();
    } else {
      const role = document.createElement("button");
      role.type = "button";
      role.className = "picker model-role";
      role.setAttribute("aria-label", m.name + " · " + t("type"));
      initPicker(role);
      choices(role, roles(), m.role);
      role.onchange = async () => {
        const custom = c.custom.map(x => x === m ? {...x, role: role.value} : x);
        if (!await saveModels(custom, false)) selectValue(role, m.role);
      };
      label.replaceWith(role);
      const btn = document.createElement("button"); btn.className = "plain"; btn.textContent = t("remove");
      btn.onclick = () => saveModels(c.custom.filter(x => x !== m));
      row.append(btn);
    }
    return row;
  }));
}
function render() {
  if (!data) return;
  const paused = data.mode === "VialPaused", locked = pending || data.mode === "Pairing" || data.mode === "Flashing";
  drawHome(data, paused, locked); drawPair(data, paused, locked);
  if (page === "Settings") settings(data);
  for (const el of document.querySelectorAll('[data-view="Home"],[data-view="Hide"],[role="tab"],#save,#language button,#add button,#models button')) el.disabled = locked;
  if (picker?.disabled) closeMenu();
  const error = localError || data.error || (!paused && page !== "Settings" ? data.hid_error : "");
  const pairError = page === "Pair" && Boolean(error);
  $("progress").classList.toggle("problem", pairError);
  if (pairError) text("progress", error);
  $("progress").title = $("progress").textContent;
  $("error").hidden = !error || pairError;
  $("error").title = error;
  text("error", error);
}
function update(s) {
  if (data && s.revision < data.revision) return;
  const pauseChanged = data && (s.mode === "VialPaused") !== (data.mode === "VialPaused");
  data = s;
  if (pauseChanged && page === "Settings" && !$("firmware").hidden) showFirmware(true);
  if (translate(s.locale)) {
    closeMenu();
    menu.replaceChildren();
    menu.removeAttribute("aria-label");
    progress = localError = lastConfig = "";
    choices($("role"), roles(), $("role").value || "keyboard");
    settings(s, true);
    document.querySelector("main").hidden = false;
  }
  if (s.mode !== "Pairing") progress = "";
  render();
}
async function run(kind, args = {}) {
  if (pending) return false;
  pending = true; localError = ""; progress = ""; render();
  try {
    await invoke("perform",{action:{kind,...args}});
    update(await invoke("snapshot"));
    return true;
  } catch (e) { localError = String(e); return false; }
  finally { pending = false; render(); }
}
async function saveModels(custom, scroll = true) {
  text("saved","");
  const result = await run("Save",{config:{...data.config, custom}});
  if (result) {
    text("saved", data.mock ? t("demoModels") : t("modelsSaved"));
    if (scroll) $("models").scrollTop = $("models").scrollHeight;
  }
  return result;
}
const showFirmware = firmwarePage(choices, () => data, value => {pending = value; render();}, update);
function navigate(view) {
  document.querySelector(".alias")?.blur();
  closeMenu();
  page = view === "Firmware" ? "Settings" : view; localError = "";
  if (page !== "Settings") showFirmware(false);
  for (const el of document.querySelectorAll("main>section")) el.hidden = el.id !== page;
  window.scrollTo(0, 0);
  if (page === "Settings" && data) {
    selectTab($(view === "Firmware" ? "firmwareTab" : "generalTab"));
    settings(data,true);
  }
  render();
}

const tabs = [$("generalTab"), $("modelsTab"), $("firmwareTab")];
function selectTab(tab) {
  closeMenu();
  const catalog = tab === $("modelsTab");
  for (const item of tabs) {
    const selected = item === tab;
    item.setAttribute("aria-selected", String(selected));
    item.tabIndex = selected ? 0 : -1;
    $(item.getAttribute("aria-controls")).hidden = !selected;
  }
  const flash = tab === $("firmwareTab");
  $("save").hidden = tab !== $("generalTab");
  document.querySelector("#Settings .footnote").hidden = flash;
  showFirmware(flash);
  $("modelHint").hidden = !catalog;
  $("bleError").hidden = catalog;
  text("saved", !catalog && data?.mock ? t("demoOnly") : "");
  dismissError();
}
for (const tab of tabs) {
  tab.onclick = () => selectTab(tab);
  tab.onkeydown = e => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    e.preventDefault();
    const next = e.key === "Home" ? tabs[0] : e.key === "End" ? tabs.at(-1) :
      tabs[(tabs.indexOf(tab) + (e.key === "ArrowLeft" ? -1 : 1) + tabs.length) % tabs.length];
    selectTab(next);
    next.focus();
  };
}
function dismissError() { $("error").hidden = true; }
$("error").onclick = dismissError;
$("Settings").addEventListener("input", dismissError);
for (const b of document.querySelectorAll("[data-view]")) b.onclick = () => invoke("panel",{view:b.dataset.view});
$("reload").onclick = $("scan").onclick = () => run("Refresh");
$("vial").onclick = () => run(data.mode === "VialPaused" ? "Resume" : "Pause");
$("scene").onchange = e => run("Demo",{scene:e.target.value});
$("kb").onchange = $("rx").onchange = render;
$("read").onclick = () => run("Inspect",{ids:ids()});
$("bind").onclick = () => run("Bind",{ids:ids()});
// Avoid WebView validation popups in the OS language when the app is overridden.
function validForm(form) {
  const field = form.querySelector("input:invalid");
  if (!field) return true;
  field.focus();
  localError = t(field.type === "number" ? "range" : field.validity.valueMissing ? "required" : "badUrl");
  render();
  return false;
}
$("add").onsubmit = async e => {
  e.preventDefault();
  if (!validForm(e.currentTarget)) return;
  const fields = {...Object.fromEntries(new FormData($("add"))), role: $("role").value};
  if (await saveModels([...data.config.custom,fields])) $("add").reset();
};
$("prefs").onsubmit = async e => {
  e.preventDefault(); text("saved","");
  if (!validForm(e.currentTarget)) return;
  const config = {...data.config, language, low:$("low").valueAsNumber, critical:$("critical").valueAsNumber,
    vial:$("url").value.trim(),ble_mode:bleMode,ble_devices:[...selectedBle],autostart:$("auto").checked};
  if (await run("Save",{config})) text("saved",data.mock ? t("demoOnly") : t("saved"));
};
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && picker) {
    e.preventDefault();
    closeMenu();
    return;
  }
  if (e.key === "Escape" && !e.repeat && !pending && data?.mode !== "Pairing" && data?.mode !== "Flashing") invoke("panel",{view:page === "Home" ? "Hide" : "Home"});
});
try {
  await listen("glass", e => { document.documentElement.dataset.glass = String(e.payload); });
  await invoke("panel", {view:"SyncAppearance"});
  await listen("snapshot", e => update(e.payload));
  await listen("progress", e => { progress=e.payload; render(); });
  await listen("view", e => navigate(e.payload));
  update(await invoke("snapshot"));
} catch (error) {
  document.querySelector("main").hidden = false;
  $("error").hidden = false; text("error",String(error));
}
