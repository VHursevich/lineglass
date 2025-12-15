// Integer timestamps and counts use BigInt. The chart may display approximate
// percentages, but classification always comes from the original counts.
const header = "start_ms\tlabel\tn\tmean_ms\tp95_le_ms\tmax_ms\tmisses\tallowed\tstatus";
const uint = (text, max = 18446744073709551615n) => {
  if (!/^(0|[1-9]\d{0,19})$/.test(text)) throw new Error("expected an unsigned integer");
  const n = BigInt(text);
  if (n > max) throw new RangeError("value outside range");
  return n;
};
const order = (a,b) => a < b ? -1 : a > b ? 1 : 0;

export function parse(text) {
  if (text.length > 8 * 1024 * 1024) throw new RangeError("The report exceeds 8 MiB.");
  const lines = text.replace(/^\uFEFF/, "").trimEnd().split(/\r?\n/);
  if (lines.shift() !== header) throw new Error("Expected the TSV header from lineglass windows.");
  if (!lines.length || lines.length > 50000) throw new RangeError("Choose a report with 1 to 50,000 rows.");
  const routes = new Map(), ticks = new Set();
  for (const [i,line] of lines.entries()) {
    try {
      const fields = line.split("\t");
      if (fields.length !== 9) throw new Error("expected nine fields");
      const [stamp,label,samples,meanText,upperText,maxText,lost,budget,status] = fields;
      if (!/^[a-zA-Z0-9][a-zA-Z0-9/._:-]{0,79}$/.test(label)) throw new Error("invalid label");
      const start = uint(stamp), n = uint(samples);
      if (n === 0n) throw new RangeError("empty series");
      const misses = uint(lost, n), allowed = uint(budget, n);
      if (status !== "small" && status !== (misses > allowed ? "miss" : "pass")) {
        throw new Error("status disagrees with budget");
      }
      const max = uint(maxText, 4294967295n);
      const upper = Number(uint(upperText, max));
      const mean = Number(meanText);
      if (!/^\d{1,10}\.\d{2}$/.test(meanText) || mean > Number(max)) throw new Error("invalid mean");
      if (!routes.has(label)) routes.set(label,new Map());
      const rows = routes.get(label);
      if (rows.has(start)) throw new Error("duplicate label and time");
      const rate = 100 * Number(misses) / Number(n);
      rows.set(start,{start,label,n,mean,upper,max,misses,allowed,status,rate});
      ticks.add(start);
    } catch (error) {
      throw new Error("Line " + (i+2) + " • " + error.message);
    }
  }
  return {routes, times:[...ticks].sort(order), labels:[...routes.keys()].sort()};
}

export function overview(rows) {
  let total=0n, misses=0n, failed=0, small=0, worst;
  for (const row of rows.values()) {
    total += row.n;
    misses += row.misses;
    if (row.status === "miss") failed++;
    if (row.status === "small") { small++; continue; }
    if (!worst || row.rate>worst.rate || (row.rate===worst.rate && row.start<worst.start)) worst=row;
  }
  return { total, misses, failed, small, worst };
}

// Combine adjacent chart columns only when there are more observed starts
// than drawable pixels. Keep the highest value and the worst budget status.
// O(rows + observed starts), never labels × timestamps in storage.
export function columns(times, rows, width, metric) {
  if (!Number.isInteger(width) || width<1) throw new RangeError("invalid width");
  const count = Math.min(times.length,width);
  const output = Array.from({length:count},()=>({peak:0,index:null,severity:-1}));
  for (const [i,start] of times.entries()) {
    const row=rows.get(start);
    if (!row) continue;
    const column=output[Math.floor(i*count/times.length)];
    if (column.index===null || row[metric]>column.peak) {
      column.index=i;
      column.peak=row[metric];
    }
    column.severity=Math.max(column.severity, row.status==="miss"?2:row.status==="pass"?1:0);
  }
  return output;
}
