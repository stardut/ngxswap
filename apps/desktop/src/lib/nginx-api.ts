import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type DetectedFile = {
  path: string;
  found: boolean;
};

export type Installation = {
  executable: DetectedFile;
  homebrew: DetectedFile;
  model: DetectedFile;
  main_config: DetectedFile;
};

export const modifiers = {
  prefix: '',
  'preferred-prefix': '^~ ',
  exact: '= ',
  regex: '~ ',
  'regex-ignore-case': '~* ',
};

export type Project = { id: string; name: string; enabled: boolean; domain_order?: string[] };

export type Route = {
  id?: string;
  project_id: string;
  matcher: keyof typeof modifiers;
  pattern: string;
  target: string;
  advanced?: string;
  enabled: boolean;
  directives: string[];
};

export type Site = {
  id?: string;
  project_id: string;
  name: string;
  port: number;
  aliases?: string[];
  listen?: string[];
  tls?: { certificate: string; key: string };
  advanced?: string;
  enabled: boolean;
  directives: string[];
  routes: Route[];
};

export type RouteKey = Pick<Route, 'matcher' | 'pattern'>;
export type RouteItem = RouteKey & { kind: 'route'; site: string };
export type Item =
  | { kind: 'project'; project: string }
  | { kind: 'site'; site: string }
  | RouteItem;
export type Edit =
  | { type: 'put_project'; project?: string; name: string }
  | { type: 'put_site'; site: Site; project?: string; previous?: string; create_only: boolean }
  | { type: 'put_route'; site: string; route: Route; project: string; new_site_port?: number; previous?: RouteKey; create_only: boolean }
  | { type: 'move'; item: Item; position: number }
  | { type: 'move_domain'; project: string; site: string; position: number }
  | { type: 'move_project_route'; route: RouteItem; position: number }
  | { type: 'delete'; item: Item }
  | { type: 'enable'; item: Item; enabled: boolean };

export type Configuration = { revision: number; sites: Site[]; projects?: Project[] };

export type ServiceStatus = { pid: number | null };
type ServiceAction = { type: 'start' | 'stop' };

export function routeExpression(route: RouteKey): string {
  return modifiers[route.matcher] + route.pattern;
}

export function editConfig(revision: number, edit: Edit): Promise<number> {
  return invoke('edit_config', { revision, edit });
}

export function detectInstallation(): Promise<Installation> {
  return invoke('detect_installation');
}

export function readConfig(): Promise<Configuration> {
  return invoke('read_config');
}

export function listenForConfigChanges(onChange: (error: string | null) => void) {
  return listen<string | null>('workspace-config-change', ({ payload }) => onChange(payload), { target: 'main' });
}

export function watchConfig(): Promise<void> {
  return invoke('watch_config');
}

export function serviceStatus(): Promise<ServiceStatus> {
  return invoke('service_status');
}

export function changeService(action: ServiceAction): Promise<ServiceStatus> {
  return invoke('change_service', { action });
}


export type ToolAction =
  | { type: 'select_nginx'; path: string }
  | { type: 'install_nginx' | 'install_cli' };

export function configureTools(action: ToolAction): Promise<string> {
  return invoke('configure_tools', { action });
}

export type LogLevel = 'all' | 'warning' | 'error';

export function nginxLogs(lines: number, level: LogLevel): Promise<{ path: string; text: string }> {
  return invoke('read_nginx_logs', { lines, level });
}
