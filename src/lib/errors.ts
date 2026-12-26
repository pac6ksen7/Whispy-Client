import { hasKey, t } from './i18n/index.svelte';
import { isAppError, type AppError } from './ipc';

export function toAppError(error: unknown): AppError {
  return isAppError(error) ? error : { code: 'unknown', detail: String(error) };
}

/** Komunikat w języku interfejsu. */
export function errorText(error: AppError): string {
  const key = `error.${error.code}`;
  return hasKey(key) ? t(key) : t('error.unknown');
}
