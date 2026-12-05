const test = require('node:test'); const assert = require('node:assert/strict');
const { parseOrderRows } = require('../src/orders.js');
test('basic rows with line numbers', () => assert.deepEqual(parseOrderRows('sku,qty\nA1,2\nB2,3\n'), [{ line: 2, sku: 'A1', qty: '2' }, { line: 3, sku: 'B2', qty: '3' }]));
test('BOM and CRLF', () => assert.deepEqual(parseOrderRows('﻿sku,qty\r\nA1,2\r\n'), [{ line: 2, sku: 'A1', qty: '2' }]));
test('quoted fields', () => assert.deepEqual(parseOrderRows('sku,qty\n"A1","2"\n'), [{ line: 2, sku: 'A1', qty: '2' }]));
test('blank trailing lines ignored', () => assert.equal(parseOrderRows('sku,qty\nA1,2\n\n\n').length, 1));
test('no trailing newline', () => assert.equal(parseOrderRows('sku,qty\nA1,2').length, 1));
