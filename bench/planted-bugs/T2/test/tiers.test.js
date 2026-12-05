const test = require('node:test'); const assert = require('node:assert/strict');
const { volumePercent } = require('../src/tiers.js');
const T = [{ min_qty: 10, percent: 5 }, { min_qty: 50, percent: 10 }];
test('no tiers', () => { assert.equal(volumePercent(undefined, 5), 0); assert.equal(volumePercent([], 5), 0); });
test('below first tier', () => assert.equal(volumePercent(T, 9), 0));
test('boundary gets the tier', () => { assert.equal(volumePercent(T, 10), 5); assert.equal(volumePercent(T, 50), 10); });
test('between tiers', () => { assert.equal(volumePercent(T, 49), 5); assert.equal(volumePercent(T, 1000), 10); });
