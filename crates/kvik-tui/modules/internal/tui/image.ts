/**
 * The images of `kvik:tui`: `ImageBitmap`, an image that is decoded once, as the `ImageBitmap` of the web, and
 * `LiveImage`, an image whose frames the program replaces.
 */
import type { ImageBitmap as Bitmap, LiveImage as Live } from "kvik:tui";

/** The size of an image in pixels. */
export interface ImageSize {
  readonly width: number;
  readonly height: number;
}

/** What `termCreateImage` gives. */
export interface CreatedImage extends ImageSize {
  readonly id: number;
}

export class ImageBitmap implements Bitmap {
  readonly #delete: (id: number) => void;
  #id: number | undefined;
  width: number;
  height: number;

  constructor(created: CreatedImage, remove: (id: number) => void) {
    this.#delete = remove;
    this.#id = created.id;
    this.width = created.width;
    this.height = created.height;
  }

  /** The id of the image in the terminal, or `undefined` after a close. */
  get id(): number | undefined {
    return this.#id;
  }

  close(): void {
    if (this.#id === undefined) return;
    this.#delete(this.#id);
    this.#id = undefined;
    this.width = 0;
    this.height = 0;
  }
}

/** What a live image needs of the terminal. */
export interface LiveImageDriver {
  /** Show `bytes` as the next frame of the image `id`, and give its size, or `undefined` when a newer frame replaced it. */
  readonly updateLiveImage: (id: number, bytes: Uint8Array) => Promise<ImageSize | undefined>;
  readonly deleteImage: (id: number) => void;
  readonly requestFrame: () => void;
}

/** A live image is an image handle whose frames `update` replaces. It starts with no size. */
export class LiveImage extends ImageBitmap implements Live {
  readonly #driver: LiveImageDriver;

  constructor(id: number, driver: LiveImageDriver) {
    super({ id, width: 0, height: 0 }, driver.deleteImage);
    this.#driver = driver;
  }

  async update(bytes: Uint8Array): Promise<void> {
    if (this.id === undefined) return;
    const shown = await this.#driver.updateLiveImage(this.id, bytes);
    if (shown === undefined) return;
    if (shown.width !== this.width || shown.height !== this.height) {
      this.width = shown.width;
      this.height = shown.height;
      this.#driver.requestFrame();
    }
  }
}

/**
 * The rows that `image` takes at `width` cells with its aspect, for cells of `cell` pixels. Without a cell size, a
 * cell is twice as high as wide, as on most terminals.
 */
export function imageRows(image: ImageSize, width: number, cell: readonly [number, number] | undefined): number {
  if (image.width === 0 || width <= 0) return 0;
  const [cellWidth, cellHeight] = cell ?? [1, 2];
  return Math.max(1, Math.ceil((width * cellWidth * image.height) / (image.width * cellHeight)));
}
