const MAP_LABELS: Record<string, string> = {
  chernarusplus: 'Chernarus',
  enoch: 'Livonia',
  livonia: 'Livonia',
  sakhal: 'Sakhal',
  namalsk: 'Namalsk',
  deerisle: 'Deer Isle',
  banov: 'Banov',
  nasdara: 'Nasdara',
  bitterroot: 'Bitterroot',
  nyheim: 'Nyheim',
  deadfall: 'Deadfall',
  iztek: 'Iztek',
  valning: 'Valning',
  alteria: 'Alteria',
  esseeker: 'Esseker',
  pripyat: 'Pripyat',
  sahrani: 'Sahrani',
  taviana: 'Taviana',
  rostow: 'Rostow',
  hashima: 'Hashima',
  chiemsee: 'Chiemsee',
  takistanplus: 'Takistan Plus',
  exclusionzone: 'Exclusion Zone',
  chernarus2035: 'Chernarus 2035',
  pnw: 'PNW',
};

const NUMBER = new Intl.NumberFormat('en-US');

export function normalizeMap(map: string): string {
  return map.trim().toLowerCase() || 'unknown';
}

export function formatMap(map: string): string {
  const key = normalizeMap(map);
  if (key === 'unknown') return 'Unknown map';
  const known = MAP_LABELS[key];
  if (known) return known;
  const words = map
    .trim()
    .replace(/[_-]+/g, ' ')
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/\s+/g, ' ')
    .trim();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

export function formatNumber(value: number): string {
  return NUMBER.format(value);
}

export function formatRelativeTime(epochSeconds: number, nowSeconds = Math.floor(Date.now() / 1000)): string {
  const diff = Math.max(0, Math.floor(nowSeconds - epochSeconds));
  if (diff < 60) return 'just now';
  if (diff < 3600) return `${Math.floor(diff / 60)} min ago`;
  if (diff < 86400) {
    const hours = Math.floor(diff / 3600);
    return hours === 1 ? '1 hr ago' : `${hours} hr ago`;
  }
  const days = Math.floor(diff / 86400);
  return days === 1 ? '1 day ago' : `${days} days ago`;
}

export function formatVerdict(verdict: string | null): string | null {
  switch (verdict) {
    case null:
    case undefined:
    case '':
      return null;
    case 'verified':
      return 'Verified by DZSA';
    case 'unverified':
      return 'Unverified by DZSA';
    case 'mismatch':
      return 'Version mismatch';
    default:
      return verdict;
  }
}

const DATE_TIME = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });

export function formatDateTime(epochSeconds: number): string {
  return DATE_TIME.format(new Date(epochSeconds * 1000));
}
