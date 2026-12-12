import assert from "node:assert/strict";
import test from "node:test";

globalThis.document = { addEventListener() {} };
const { divideMinorUnitsByRate, multiplyMinorUnitsByRate, toMinorUnits } = await import(
  "./ui.js"
);

test("convierte importes USD a moneda local con precisión decimal", () => {
  assert.equal(toMinorUnits("1.005"), 101);
  assert.equal(multiplyMinorUnitsByRate(400, "2"), 800);
  assert.equal(multiplyMinorUnitsByRate(101, "2.124"), 215);
  assert.equal(divideMinorUnitsByRate(800, "2"), 400);
  assert.equal(divideMinorUnitsByRate(215, "2.124"), 101);
});