export const repo = 'https://github.com/robhanlon22/rsMeter';
export const url = (path = '') => import.meta.env.BASE_URL.replace(/\/$/, '') + '/' + path;
export const source = (path: string) => repo + '/blob/main/' + path;
