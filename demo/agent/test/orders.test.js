import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { handle } from '../src/server.js';

async function withServer(fn) {
  const server = createServer(handle).listen(0);
  await new Promise((resolve) => server.once('listening', resolve));
  const base = `http://localhost:${server.address().port}`;
  try {
    await fn(base);
  } finally {
    server.close();
  }
}

test('places an order and reads it back', () =>
  withServer(async (base) => {
    const placed = await fetch(`${base}/orders`, {
      method: 'POST',
      body: JSON.stringify({ customer: 'Ada', items: [{ sku: 'TEA-01', quantity: 2 }] }),
    });
    assert.equal(placed.status, 201);
    const order = await placed.json();
    assert.equal(order.status, 'placed');

    const read = await fetch(`${base}/orders/${order.id}`);
    assert.deepEqual(await read.json(), order);

    const list = await (await fetch(`${base}/orders`)).json();
    assert.ok(list.some((o) => o.id === order.id));
  }));

test('rejects an invalid order', () =>
  withServer(async (base) => {
    const res = await fetch(`${base}/orders`, { method: 'POST', body: JSON.stringify({ items: [] }) });
    assert.equal(res.status, 400);
    assert.deepEqual(await res.json(), { error: 'customer is required' });
  }));

test('unknown order is 404', () =>
  withServer(async (base) => {
    const res = await fetch(`${base}/orders/nope`);
    assert.equal(res.status, 404);
  }));
