'use strict';
// Preloaded with `node -r` to make the wrapper believe it runs on another platform.
Object.defineProperty(process, 'platform', { value: process.env.MOCK_PLATFORM });
Object.defineProperty(process, 'arch', { value: process.env.MOCK_ARCH });
