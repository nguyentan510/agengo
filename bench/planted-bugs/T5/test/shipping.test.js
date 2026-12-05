const test = require('node:test'); const assert = require('node:assert/strict');
const { shipping } = require('../src/shipping.js');
const L = (gross, net = gross) => ({ gross, net });
test('charged below threshold', () => assert.deepEqual(shipping([L(40000)]), { subtotal: 40000, fee: 30000, vat: 3000 }));
test('free at threshold', () => assert.deepEqual(shipping([L(2000000)]), { subtotal: 2000000, fee: 0, vat: 0 }));
test('just below threshold', () => assert.equal(shipping([L(1999999)]).fee, 30000));
test('sums several lines', () => assert.equal(shipping([L(1000000), L(1000000)]).fee, 0));
