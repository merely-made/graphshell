export async function offline(status) {
    try {
        // Do not request a service-worker update during an offline reload.
        if (!navigator.onLine && navigator.serviceWorker.controller) {
            await navigator.serviceWorker.ready;
            status.textContent = 'Available offline';
            return;
        }
        const registration = await navigator.serviceWorker.register('./offline.js');
        const worker = registration.installing;
        if (worker) await new Promise((resolve, reject) => {
            const check = () => {
                if (worker.state === 'redundant') reject(Error('Offline install failed'));
                if (['activated', 'installed'].includes(worker.state)) resolve();
            };
            worker.addEventListener('statechange', check);
            check();
        });
        await navigator.serviceWorker.ready;
        status.textContent = 'Available offline';
    } catch {
        status.textContent = 'Offline storage unavailable';
    }
}
