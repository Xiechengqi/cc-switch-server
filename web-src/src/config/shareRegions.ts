// Built-in presets for Client setup and the Share Router selector, which also accepts a custom domain.

export interface ShareRegion {
  region: string;
  baseUrl: string;
}

export const SHARE_REGIONS: ShareRegion[] = [
  { region: "japan", baseUrl: "jptokenswitch.cc" },
  { region: "singapore", baseUrl: "sgptokenswitch.cc" },
];

export const DEFAULT_SHARE_ROUTER_DOMAIN =
  SHARE_REGIONS[0]?.baseUrl ?? "jptokenswitch.cc";
