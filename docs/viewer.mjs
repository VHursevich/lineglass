import { parse, overview, columns } from "./windows.mjs";

const el=id=>document.getElementById(id);
const canvas=el("chart"), slider=el("position");
const number=value=>value.toLocaleString("en-US");
const fixed=value=>value.toFixed(2);
let data, rows, summary, bars, active=0, baseline=0, request=0;

function show(text,label) {
  const report=parse(text);
  data=report;
  el("error").textContent="";
  el("source").textContent=label;
  el("view").hidden=false;
  el("route").replaceChildren(...data.labels.map(label=>new Option(label,label)));
  slider.max=data.times.length-1;
  changeRoute();
}

function changeRoute() {
  rows=data.routes.get(el("route").value);
  summary=overview(rows);
  const first=data.times.findIndex(t=>rows.has(t));
  active=summary.worst?data.times.indexOf(summary.worst.start):first;
  baseline=first;
  el("first").textContent=number(data.times[0])+" ms";
  el("last").textContent=number(data.times.at(-1))+" ms";
  el("totals").textContent=number(summary.total)+" requests · "+summary.failed+
    " missed windows / "+(rows.size-summary.small)+" eligible · "+summary.small+" small";
  resize();
}

function resize() {
  if (!data) return;
  const ratio=window.devicePixelRatio || 1;
  const width=Math.max(1,canvas.clientWidth);
  canvas.width=Math.round(width*ratio);
  canvas.height=Math.round(canvas.clientHeight*ratio);
  bars=columns(data.times,rows,Math.max(1,Math.floor(width/3)),el("metric").value);
  el("compression").textContent=bars.length<data.times.length ?
    "Grouped for this screen. Each column shows its highest value and worst budget status. Use the slider for individual windows." : "";
  select(active);
}

function draw() {
  const ctx=canvas.getContext("2d");
  const width=canvas.clientWidth,height=canvas.clientHeight;
  const metric=el("metric").value;
  const max=Math.max(...bars.map(b=>b.peak));
  const scale=metric==="rate"?Math.max(1,Math.ceil(max/5)*5):Math.max(1,Math.ceil(max));
  const step=width/bars.length;
  const column=i=>Math.floor(i*bars.length/data.times.length);
  const colors=getComputedStyle(document.documentElement);
  const paint=name=>colors.getPropertyValue("--"+name);
  ctx.setTransform(canvas.width/width,0,0,canvas.height/height,0,0);
  ctx.clearRect(0,0,width,height);
  const floor=height-6, usable=height-32;
  ctx.font="12px monospace";
  ctx.fillStyle=paint("muted");
  ctx.fillText(scale+(metric==="rate"?"%":" ms"),0,13);
  ctx.fillStyle=paint("line");
  for (let n=0;n<3;n++) ctx.fillRect(0,floor-n*usable/2,width,1);
  for (const [i,bar] of bars.entries()) {
    if (bar.index===null) continue;
    const h=Math.max(2,usable*bar.peak/scale);
    const gap=Math.min(5,step*.25);
    ctx.fillStyle=paint(["small","pass","miss"][bar.severity]);
    ctx.fillRect(i*step+gap/2,floor-h,step-gap,h);
  }
  ctx.strokeStyle=paint("fg");
  ctx.lineWidth=1.5;
  ctx.strokeRect(column(active)*step+1,19,step-2,height-21);
  ctx.fillStyle=paint("fg");
  ctx.fillRect(column(baseline)*step,15,step,2);
}

function select(index) {
  active=index;
  slider.value=index;
  const current=rows.get(data.times[index]);
  const base=rows.get(data.times[baseline]);
  el("pin").disabled=!current || index===baseline;
  const metric=el("metric").value;
  const format={
    rate:r=>fixed(r.rate)+"%",
    upper:r=>"≤ "+number(r.upper)+" ms",
    mean:r=>fixed(r.mean)+" ms"
  };
  el("value").textContent=current?format[metric](current):"No samples";
  const stamp=number(data.times[index])+" ms";
  el("status").textContent=stamp+(current?" · "+current.status:"");
  slider.setAttribute("aria-valuetext",el("status").textContent);
  const body=el("metrics");
  body.replaceChildren();
  for (const [title,fn] of [
    ["Start (ms)",r=>number(r.start)],
    ["Observations",r=>number(r.n)],
    ["Mean",format.mean],
    ["p95",format.upper],
    ["Maximum",r=>number(r.max)+" ms"],
    ["Misses / allowed",r=>number(r.misses)+" / "+number(r.allowed)],
    ["Miss rate",format.rate],
    ["Budget",r=>r.status]
  ]) {
    const row=body.insertRow();
    row.insertCell().textContent=title;
    row.insertCell().textContent=fn(base);
    row.insertCell().textContent=current?fn(current):"—";
  }
  const eligible=current && current.status!=="small" && base.status!=="small";
  const diff=eligible?current.rate-base.rate:0;
  el("details").textContent=eligible?
    "Miss rate change "+(diff>0?"+":"")+fixed(diff)+" percentage points from the pinned window." :
    "This pair has an absent or undersized window.";
  draw();
}

canvas.onclick=event=>{
  const bounds=canvas.getBoundingClientRect();
  const fraction=Math.max(0,Math.min(.999999,(event.clientX-bounds.left)/bounds.width));
  const bar=bars[Math.floor(fraction*bars.length)];
  select(bar.index ?? Math.floor(fraction*data.times.length));
};
slider.oninput=()=>select(Number(slider.value));
el("route").onchange=changeRoute;
el("metric").onchange=resize;
el("pin").onclick=()=>{baseline=active;select(active)};
el("open").onclick=()=>el("file").click();
el("file").onchange=async event=>{
  const file=event.target.files[0];
  event.target.value="";
  if (!file) return;
  const id=++request;
  try {
    if (file.size>8*1024*1024) throw new RangeError("Choose a report under 8 MiB.");
    const text=await file.text();
    if (id===request) show(text,file.name+" · read locally");
  } catch (error) {
    if (id===request) el("error").textContent=error.message;
  }
};
async function demo() {
  const id=++request;
  try {
    const response=await fetch("./demo.tsv");
    if (!response.ok) throw new Error("Cannot load example.");
    const text=await response.text();
    if (id===request) show(text,"Synthetic replay · 60,000 events · 1 s windows · target 93% within 200 ms");
  } catch (error) {
    if (id===request) el("error").textContent=error.message;
  }
}
window.addEventListener("resize",resize);
el("demo").onclick=demo;
demo();
