import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { parse, overview, columns } from "../docs/windows.mjs";

const demo = readFileSync(new URL("../docs/demo.tsv",import.meta.url),"utf8");
const header = demo.split("\n")[0] + "\n";

test("the two slowdowns affect different routes",()=>{
  const {routes,times}=parse(demo);
  assert.equal(times.length,30);
  const browse=overview(routes.get("browse"));
  assert.equal(browse.failed,5);
  assert.equal(browse.total,30000n);
  assert.equal(browse.worst.start,8000n);
  assert.equal(overview(routes.get("write")).failed,3);
  assert.equal(routes.get("write").get(8000n).status,"pass");
});

test("reordered input and 64-bit timestamps",()=>{
  const report=parse(header+"18446744073709551615\tq\t1\t0.00\t0\t0\t0\t0\tsmall\n0\tq\t1\t0.00\t0\t0\t0\t0\tpass");
  assert.deepEqual(report.times,[0n,18446744073709551615n]);
  assert.equal(overview(report.routes.get("q")).small,1);
});

test("reject malformed rows, duplicate keys and misleading status",()=>{
  for (const row of ["0\tq\t0\t5.00\t5\t5\t0\t0\tpass","0\tq\t1\t5.00\t5\t5\t1\t0\tpass",
    "0\tq\t1\tNaN\t5\t5\t1\t0\tmiss","0\t<q>\t1\t5.00\t5\t5\t0\t0\tpass"]) {
    assert.throws(()=>parse(header+row));
  }
  assert.throws(()=>parse(demo+demo.split("\n")[1]));
});

test("column compression preserves peaks and failed budgets",()=>{
  const {routes,times}=parse(demo);
  const bars=columns(times,routes.get("browse"),3,"rate");
  assert.equal(bars.length,3);
  assert.equal(bars[0].index,8);
  assert.deepEqual(bars.map(b=>b.severity),[2,2,1]);
  const sparse=columns([0n,1n,2n],routes.get("browse"),20,"upper");
  assert.equal(sparse[2].index,null);
});
