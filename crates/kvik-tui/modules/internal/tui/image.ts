/**
 * The images of `kvik:tui`: `ImageBitmap`, an image that is decoded once, as the `ImageBitmap` of the web, and
 * `LiveImage`, an image whose frames the program replaces.
 */
import { termDeleteImage, termRequestFrame, termUpdateLiveImage } from "kvik:internal/tui/native";
import type { ImageBitmap as Bitmap, LiveImage as Live } from "kvik:tui";

export class ImageBitmap implements Bitmap {
  #id: number | undefined;
  width: number;
  height: number;

  constructor(id: number, width: number, height: number) {
    this.#id = id;
    this.width = width;
    this.height = height;
  }

  /** The id of the image in the terminal, or `undefined` after a close. */
  get id(): number | undefined {
    return this.#id;
  }

  close(): void {
    if (this.#id === undefined) return;
    termDeleteImage(this.#id);
    this.#id = undefined;
    this.width = 0;
    this.height = 0;
  }
}

/** A live image is an image handle whose frames `update` replaces. It starts with no size. */
export class LiveImage extends ImageBitmap implements Live {
  constructor(id: number) {
    super(id, 0, 0);
  }

  async update(bytes: Uint8Array): Promise<void> {
    if (this.id === undefined) return;
    const shown = await termUpdateLiveImage(this.id, bytes);
    if (shown === undefined) return;
    if (shown.width !== this.width || shown.height !== this.height) {
      this.width = shown.width;
      this.height = shown.height;
      termRequestFrame(0);
    }
  }
}
