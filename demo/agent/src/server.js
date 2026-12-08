// The orders API: JSON over node:http.
//
//   GET  /orders       all orders, newest first
//   POST /orders       place an order: { "customer": "...", "items": [{ "sku": "...", "quantity": 1 }] }
//   GET  /orders/:id   one order

import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import { createOrder, getOrder, listOrders, validateOrder } from './orders.js';

function send(res, status, body) {
  res.writeHead(status, { 'content-type': 'application/json' });
  res.end(JSON.stringify(body));
}

async function readJson(req) {
  let raw = '';
  for await (const chunk of req) raw += chunk;
  return JSON.parse(raw || '{}');
}

export async function handle(req, res) {
  const { pathname } = new URL(req.url, 'http://localhost');
  try {
    if (pathname === '/orders' && req.method === 'GET') {
      return send(res, 200, listOrders());
    }
    if (pathname === '/orders' && req.method === 'POST') {
      const input = await readJson(req);
      const error = validateOrder(input);
      if (error) return send(res, 400, { error });
      return send(res, 201, createOrder(input));
    }
    const match = pathname.match(/^\/orders\/([^/]+)$/);
    if (match && req.method === 'GET') {
      const order = getOrder(match[1]);
      return order ? send(res, 200, order) : send(res, 404, { error: 'order not found' });
    }
    return send(res, 404, { error: 'not found' });
  } catch (err) {
    if (err instanceof SyntaxError) return send(res, 400, { error: 'invalid JSON' });
    console.error(err);
    return send(res, 500, { error: 'internal error' });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const port = Number(process.env.PORT ?? 3000);
  createServer(handle).listen(port, () => console.log(`orders service on http://localhost:${port}`));
}
