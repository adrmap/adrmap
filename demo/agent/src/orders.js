// The orders of the service. For now they live in memory and are lost on restart.

import { randomUUID } from 'node:crypto';

const orders = new Map();

/** Validates a new order: `{ customer, items: [{ sku, quantity }] }`. Returns an error message or null. */
export function validateOrder(input) {
  if (!input || typeof input.customer !== 'string' || input.customer.trim() === '') {
    return 'customer is required';
  }
  if (!Array.isArray(input.items) || input.items.length === 0) {
    return 'items must be a non-empty list';
  }
  for (const item of input.items) {
    if (typeof item.sku !== 'string' || !Number.isInteger(item.quantity) || item.quantity < 1) {
      return 'every item needs a sku and a positive integer quantity';
    }
  }
  return null;
}

export function createOrder(input) {
  const order = {
    id: randomUUID(),
    customer: input.customer.trim(),
    items: input.items.map(({ sku, quantity }) => ({ sku, quantity })),
    status: 'placed',
    createdAt: new Date().toISOString(),
  };
  orders.set(order.id, order);
  return order;
}

export function getOrder(id) {
  return orders.get(id) ?? null;
}

export function listOrders() {
  return [...orders.values()].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}
