const test = require('node:test'); const assert = require('node:assert/strict');
const { parseArgs } = require('../src/args.js');
test('defaults', () => assert.deepEqual(parseArgs(['o.csv', 'p.json']), { orders: 'o.csv', prices: 'p.json', tier: 'none', tierPercent: 0 }));
test('option anywhere', () => { assert.equal(parseArgs(['--customer-tier', 'gold', 'o', 'p']).tierPercent, 3); assert.equal(parseArgs(['o', '--customer-tier=silver', 'p']).tierPercent, 1); });
test('errors', () => {
  assert.throws(() => parseArgs(['o']), (e) => e.exitCode === 2);
  assert.throws(() => parseArgs(['o', 'p', '--customer-tier', 'platinum']), (e) => e.exitCode === 1);
  assert.throws(() => parseArgs(['o', 'p', '--foo']), (e) => e.exitCode === 1);
  assert.throws(() => parseArgs(['o', 'p', '--customer-tier']), (e) => e.exitCode === 1);
});
