import { t } from "./i18n.mjs";
const { core: { invoke }, event: { listen } } = window.__TAURI__;
const $ = id => document.getElementById(id);
const text = (id, value) => { $(id).textContent = value; };

export function firmwarePage(choices, state, lock, update) {
  let view, active = false, running = false, review, error, phase, rescan, armTimer;
  const device = () => view?.devices[Number($("fwDevice").value)];
  const busy = () => running || state().mode !== "Monitoring";
  function draw() {
    if (!active) return;
    const demo = Boolean(state().mock);
    const role = d => t(d.receiver ? "receiver" : "keyboard");
    const entries = view?.devices.map((d,i) => {
      const name = d.name || t("fwUnknown");
      if (d.boot) return [String(i), name];
      const label = demo && d.receiver ? t(d.online ? "fwLinked" : "fwDetached") :
        view.devices.length > 1 ? d.ids + " #" + (i+1) : "";
      return [String(i), [role(d),label,name].filter(Boolean).join(" · ")];
    }) || [];
    const pick = $("fwDevice");
    choices(pick, entries.length ? entries : [["", t("fwMissing")]], view?.uid ? "0" : pick.value);
    const d = device(), boot = Boolean(view?.uid), file = view?.file;
    $("fwPanel").hidden = Boolean(review);
    $("fwReview").hidden = !review;
    $("firmware").querySelector(".fwDemo").hidden = !demo;
    const origin = boot ? view.source : d;
    $("firmware").querySelector("h2 use").setAttribute("href", origin?.receiver ? "#receiver" : "#keyboard");
    text("fwType", boot ? t("fwReady") + (origin ? " · " + role(origin) : "") :
      t(!d ? "fwTarget" : d.receiver ? "fwReceiver" : "fwKeyboard"));
    text("fwIds", d?.ids || "USB");
    text("fwUid", boot ? "UID " + view.uid : "Vial");
    const size = file ? t("fwBytes", view.size) : "";
    text("fwSize", size);
    text("fwName", file || t("fwNoFile"));
    $("fwName").title = file || "";
    $("fwScan").disabled = busy();
    pick.disabled = busy() || boot || !entries.length;
    $("fwPick").disabled = busy() || Boolean(error && !view);
    $("fwSwitch").hidden = !demo || !boot || !file;
    text("fwSwitch",t(view?.matched ? "fwMismatch" : "fwMatch"));
    $("fwSwitch").disabled = busy();
    const holding = phase?.phase === "fwHold";
    const action = $("fwAction");
    action.disabled = !holding && (busy() || (!view?.done && (!d || (boot && !view.matched))));
    text("fwAction", t(holding ? "fwCancel" : running ? "fwWorking" : view?.done ? "fwScanAgain" : boot ? "fwStart" : "fwEnter"));
    const note = $("fwNote");
    const mismatch = boot && file && !view.matched;
    const key = error || (view?.done ? "fwDone" : !d ? "fwPlug" : !boot ? (d.receiver ? "fwDisconnect" : file ? "fwValid" : "fwFirst") :
      !file ? "fwWait" : mismatch ? "Mismatch" : "fwMatched");
    note.textContent = phase ? t(phase.phase, holding ? phase.count : phase.percent) + (holding ? " · " + phase.keys : "") : t(key);
    note.title = note.textContent;
    note.className = phase ? "" : error || mismatch ? "problem" : view?.matched || view?.done ? "fwOk" : "";
    $("fwBar").style.width = (phase?.percent || (view?.done ? 100 : 0)) + "%";
    $("fwPanel").classList.toggle("fwMessage", Boolean((error && (!view || d?.receiver)) || view?.done || holding));
    if (!review) return;
    const writing = review.kind === "Confirm";
    text("fwHeading", t(writing ? "fwDanger" : d.receiver ? "fwRxHeading" : "fwBefore"));
    const prefix = origin ? role(origin) + (writing && origin.ids !== d.ids ? " " + origin.ids : "") : "USB";
    text("fwProduct", prefix + " · " + (d.name || t("fwUnknown")));
    text("fwIdentity", d.ids + (writing ? "   UID " + view.uid : ""));
    text("fwPackage", writing ? file + " · " + size : "");
    text("fwWarning", t(writing ? "fwRisk" : d.receiver ? "fwRxWarning" : "fwCable"));
    text("fwConfirm", t(writing ? "fwConfirm" : "fwProceed"));
    $("fwConfirm").classList.toggle("destructive",writing);
    // The bottom buttons overlap. A double click must not accept the new
    // prompt. Also require reaching the end of long product and file names.
    const details = $("fwDetails"), prompt = review;
    details.scrollTop = 0;
    $("fwConfirm").disabled = true;
    clearTimeout(armTimer);
    let armed = false;
    const enable = () => {
      if (review !== prompt || !active || !armed || busy()) return;
      if (details.scrollTop + details.clientHeight >= details.scrollHeight - 1) $("fwConfirm").disabled = false;
    };
    details.onscroll = enable;
    armTimer = setTimeout(() => { armed = true; enable(); }, 850);
    $("fwCancel").focus();
  }
  async function request(kind, args = {}) {
    if (!active || running) return;
    clearTimeout(rescan);
    if (kind === "Scan") args.manual ??= false;
    review = error = null;
    if (busy()) { error = "fwLocked"; draw(); return; }
    running = true;
    phase = {phase: kind === "Scan" ? "fwScan" : kind === "CheckReceiver" ? "fwCheckLink" : "fwCheck"};
    lock(true);
    draw();
    try {
      view = await invoke("firmware",{request:{kind,...args}});
      if (kind === "CheckReceiver" && view.receiver_ticket != null) {
        review = {kind:"Jump", index:args.index, ticket:view.receiver_ticket};
      }
      if (kind === "Review" && view.ticket != null) review = {kind:"Confirm", ticket:view.ticket};
    } catch (e) {
      if (e !== "Cancelled") {
        try { t(e); error = e; } catch { error = "fwInvalid"; }
        const retry = ["RadioActive","RxUnknown","DuplicateRx"].includes(error);
        if (!retry && (kind !== "Pick" || !["BadHash","BadLength","BadMagic","BadUid","FileError"].includes(error))) view = null;
      }
      if (view && kind === "Pick") {view.file = null; view.matched = false;}
    } finally {
      // The reply can arrive before the final Monitoring event.
      if (state().mode === "Flashing") {
        try { update(await invoke("snapshot")); } catch { error = "fwInvalid"; }
      }
      phase = null;
      running = false;
      lock(false);
      draw();
    }
  }
  $("fwScan").onclick = () => request("Scan", {manual:true});
  $("fwDevice").onchange = () => {error = null; draw();};
  $("fwPick").onclick = () => request("Pick", {mismatch:false});
  $("fwSwitch").onclick = () => request("Pick", {mismatch:view.matched});
  $("fwAction").onclick = () => {
    if (phase?.phase === "fwHold") return invoke("cancel_unlock");
    if (!view || view.done) return request("Scan");
    if (view.uid) return request("Review");
    const index = Number($("fwDevice").value);
    if (device().receiver) return request("CheckReceiver",{index});
    review = {kind:"Jump",index};
    draw();
  };
  $("fwCancel").onclick = () => {
    if (review?.ticket != null) request("Dismiss");
    else { review = null; draw(); }
  };
  $("fwConfirm").onclick = () => {
    if (!review || busy() || $("fwConfirm").disabled) return;
    const {kind,...args} = review;
    request(kind,args);
  };
  listen("firmware-progress", e => {
    if (running) { phase = e.payload; draw(); }
  });
  listen("firmware-change", () => {
    // Never auto-probe after an interruption or reset the recovery interlock.
    if (!active || running || error || view?.done) return;
    review = null; view = null; draw();
    clearTimeout(rescan);
    rescan = setTimeout(() => request("Scan"), 250);
  });
  return enabled => {
    clearTimeout(rescan);
    clearTimeout(armTimer);
    if (review?.ticket != null && !running) invoke("firmware",{request:{kind:"Dismiss"}}).catch(() => {});
    active = enabled;
    review = view = error = null;
    if (active) request("Scan");
  };
}
