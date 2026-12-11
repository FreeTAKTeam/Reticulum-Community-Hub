/**
 * Runs `refresh` at most once at a time. Requests that arrive while a run is in
 * flight collapse into one follow-up run, so a burst of change signals costs at
 * most two fetches and the last one always sees the newest server state.
 */
export const createCoalescedRefresh = (refresh: () => Promise<void>) => {
  let running: Promise<void> | null = null;
  let queued = false;

  const request = (): Promise<void> => {
    if (running) {
      queued = true;
      return running;
    }
    running = (async () => {
      try {
        do {
          queued = false;
          await refresh();
        } while (queued);
      } finally {
        running = null;
      }
    })();
    return running;
  };

  return request;
};
