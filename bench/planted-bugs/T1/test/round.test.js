const test = require('node:test'); const assert = require('node:assert/strict');
const { roundHalfUp, percentOf } = require('../src/round.js');
test('halves round up', () => { assert.equal(roundHalfUp(1330 * 5, 100), 67); assert.equal(roundHalfUp(5, 10), 1); assert.equal(roundHalfUp(4, 10), 0); });
test('exact division', () => { assert.equal(roundHalfUp(200, 100), 2); assert.equal(percentOf(190000, 3), 5700); });
test('percentOf typical amounts', () => { assert.equal(percentOf(1235, 10), 124); assert.equal(percentOf(0, 8), 0); assert.equal(percentOf(2000000, 10), 200000); });
test('rejects bad input', () => { assert.throws(() => roundHalfUp(-1, 2), RangeError); assert.throws(() => roundHalfUp(1, 0), RangeError); });
