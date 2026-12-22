import { describe, expect, it } from 'vitest';
import { runWithConcurrency } from './pool';

const tick = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

describe('runWithConcurrency', () => {
  it('visits every item once and never exceeds the limit', async () => {
    const items = Array.from({ length: 23 }, (_, i) => i);
    const visited: number[] = [];
    let active = 0;
    let peak = 0;

    await runWithConcurrency(items, 4, async (item) => {
      active += 1;
      peak = Math.max(peak, active);
      visited.push(item);
      await tick(1);
      active -= 1;
    });

    expect(peak).toBeLessThanOrEqual(4);
    expect(peak).toBeGreaterThan(1);
    expect([...visited].sort((a, b) => a - b)).toEqual(items);
  });

  it('handles empty input and limits larger than the input', async () => {
    let calls = 0;
    await runWithConcurrency([], 8, async () => {
      calls += 1;
    });
    await runWithConcurrency([1, 2], 8, async () => {
      calls += 1;
    });
    expect(calls).toBe(2);
  });

  it('treats a zero or negative limit as one worker', async () => {
    const order: number[] = [];
    let active = 0;
    await runWithConcurrency([1, 2, 3], 0, async (item) => {
      active += 1;
      expect(active).toBe(1);
      await tick(1);
      order.push(item);
      active -= 1;
    });
    expect(order).toEqual([1, 2, 3]);
  });
});
