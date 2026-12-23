(function (scope) {
  scope.RISTAR_WEB = {
    SCREEN_W: 320,
    SCREEN_H: 224,
    CONTROL_INTS: 16,
    FRAME: 0,
    PAD: 2,
    LAST_PAD: 3,
    PAUSE: 4,
    STOP: 5,
    WAKE: 6,
    AUDIO_ON: 7,
    AUDIO_READ: 8,
    AUDIO_WRITE: 9,
    AUDIO_RATE: 48000,
    AUDIO_RING_FRAMES: 16384,
    AUDIO_TARGET_FRAMES: 3072,
    SAVED_GAME: "ristar-game",
    ROM_SIZE: 2097152,
  };
})(typeof self === "undefined" ? window : self);
