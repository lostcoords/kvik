/** Streaming multi-byte string decoding, matching `node:string_decoder`. */
declare module "node:string_decoder" {
  export class StringDecoder {
    constructor(encoding?: string);
    readonly encoding: string;
    write(buffer: string | ArrayBufferView): string;
    end(buffer?: string | ArrayBufferView): string;
  }

  const stringDecoder: {
    readonly StringDecoder: typeof StringDecoder;
  };
  export default stringDecoder;
}
