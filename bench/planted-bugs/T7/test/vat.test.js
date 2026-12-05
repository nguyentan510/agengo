const test = require('node:test'); const assert = require('node:assert/strict');
const { lineVat } = require('../src/vat.js');
test('half up', () => assert.deepEqual(lineVat(1235, 10), { net: 1235, vat: 124, total: 1359 }));
test('8 percent', () => assert.deepEqual(lineVat(40000, 8), { net: 40000, vat: 3200, total: 43200 }));
test('zero', () => assert.deepEqual(lineVat(0, 10), { net: 0, vat: 0, total: 0 }));
test('large amounts exact', () => assert.deepEqual(lineVat(25000000000, 10), { net: 25000000000, vat: 2500000000, total: 27500000000 }));
test('rejects negatives', () => assert.throws(() => lineVat(-1, 10), RangeError));
