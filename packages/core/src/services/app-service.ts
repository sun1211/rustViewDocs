// Boot: settings, capabilities, fonts (architect §4.6 AppService).

import type { FontFile } from "../domain/models.js";
import { deriveCapabilities, type PlatformCapabilities, type PlatformDeclaration } from "../features/capabilities/capabilities.js";
import type { DocumentEngine } from "../interfaces/document-engine.js";
import type { Log } from "../log/log.js";
import { silentLog } from "../log/log.js";
import type { FontService } from "./font-service.js";
import type { SettingsService } from "./settings-service.js";

/** Result of booting the app. */
export interface BootResult { readonly capabilities: PlatformCapabilities; readonly fontsRegistered: number }

/** Orchestrates startup once per app. */
export class AppService {
  constructor(private readonly deps: { readonly engine: DocumentEngine; readonly settings: SettingsService; readonly fonts: FontService; readonly platform: PlatformDeclaration; readonly log?: Log }) {}

  /** 1. capabilities from platform + engine, 2. bundled fonts, 3. log the outcome (counts only). */
  async boot(pack: readonly FontFile[]): Promise<BootResult> {
    const log = this.deps.log ?? silentLog;
    // 1. Capabilities are data: the UI hides unsupported features from this answer
    const capabilities = deriveCapabilities(this.deps.platform, this.deps.engine.capabilities);
    // 2. The font pack is mandatory where there is no system font scan (web, mobile)
    const fontsRegistered = await this.deps.fonts.register(pack);
    // 3. Settings were loaded by the settings service constructor; touching `view` validates them now
    void this.deps.settings.view;
    log.info("app booted", { count: fontsRegistered, engineApiVersion: this.deps.engine.engineApiVersion });
    return { capabilities, fontsRegistered };
  }
}
