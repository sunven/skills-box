import { app } from "./app";
import { attachment } from "./attachment";
import { batch } from "./batch";
import { detail } from "./detail";
import { discovery } from "./discovery";
import { environment } from "./environment";
import { expert } from "./expert";
import { install } from "./install";
import { marketplace } from "./marketplace";
import { mutation } from "./mutation";
import { nav } from "./nav";
import { plugin } from "./plugin";
import { scope } from "./scope";
import { settings } from "./settings";
import { update } from "./update";

/** The reference catalog: every other locale is checked against its keys. */
export const zhCN = {
  app,
  attachment,
  batch,
  detail,
  discovery,
  environment,
  expert,
  install,
  marketplace,
  mutation,
  nav,
  plugin,
  scope,
  settings,
  update,
} as const;
