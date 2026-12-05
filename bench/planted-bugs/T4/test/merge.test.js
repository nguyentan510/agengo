const test = require('node:test'); const assert = require('node:assert/strict');
const { mergeRows } = require('../src/merge.js');
test('sums qty and keeps first-appearance order', () => assert.deepEqual(mergeRows([{ sku: 'B2', qty: 4 }, { sku: 'A1', qty: 3 }, { sku: 'B2', qty: 6 }]), [{ sku: 'B2', qty: 10 }, { sku: 'A1', qty: 3 }]));
test('sku is upper-cased in the result', () => assert.deepEqual(mergeRows([{ sku: 'a1', qty: 1 }]), [{ sku: 'A1', qty: 1 }]));
test('sku is trimmed', () => assert.deepEqual(mergeRows([{ sku: ' A1 ', qty: 1 }, { sku: 'A1', qty: 2 }]), [{ sku: 'A1', qty: 3 }]));
test('empty input', () => assert.deepEqual(mergeRows([]), []));
