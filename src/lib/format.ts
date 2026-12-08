const integer = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 0 });
const price = new Intl.NumberFormat("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const percent = new Intl.NumberFormat("en-IN", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
  signDisplay: "exceptZero",
});

/** Indian digit grouping: 12,34,567. */
export const formatCount = (value: number) => integer.format(value);
export const formatPrice = (value: number) => price.format(value);

/** Rupees to crores, the unit NSE reports traded value in. */
export const formatCrores = (rupees: number) => price.format(rupees / 1e7);

export function changePercent(close: number, prevClose: number): number | null {
  if (!prevClose) return null;
  return ((close - prevClose) / prevClose) * 100;
}

export const formatPercent = (value: number) => `${percent.format(value)}%`;

export function plural(count: number, one: string, many = `${one}s`): string {
  return `${formatCount(count)} ${count === 1 ? one : many}`;
}
