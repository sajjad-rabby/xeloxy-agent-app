"""The warm speech to text worker.

The command line tool loads the model on every run, and the load is most of
the time a transcription takes. This worker loads the model once and stays
alive, so a transcription is only the work of the transcription.

The protocol is one line each way. A path in, a line out. The line starts
with ``__ready__`` when the model is loaded, ``__ok__`` when the transcript
follows, and ``__error__`` when the work could not be done.
"""

import sys

from faster_whisper import WhisperModel


def main() -> int:
    model_name = sys.argv[1] if len(sys.argv) > 1 else "base"
    model = WhisperModel(model_name, device="cpu", compute_type="int8")
    sys.stdout.write("__ready__\n")
    sys.stdout.flush()

    while True:
        line = sys.stdin.readline()
        if not line:
            break
        path = line.strip()
        if not path:
            continue
        try:
            segments, _ = model.transcribe(path, beam_size=1, vad_filter=False)
            text = " ".join(segment.text for segment in segments).strip()
            text = text.replace("\r", " ").replace("\n", " ")
            sys.stdout.write("__ok__" + text + "\n")
        except Exception as error:  # noqa: BLE001 - the reason is sent back
            message = str(error).replace("\r", " ").replace("\n", " ")
            sys.stdout.write("__error__" + message + "\n")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main())
