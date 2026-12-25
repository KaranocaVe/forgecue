using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;
using Windows.Win32;
using Windows.Win32.Foundation;
using Windows.Win32.Graphics.Gdi;
using Windows.Win32.Storage.Xps;

namespace ForgeCue.App.Services;

/// <summary>
/// Deterministic WinUI 3 screenshot capture for <c>--screenshot-demo</c> visual QA.
/// Captures the full DWM / WinUI 3 / Mica / Acrylic / TitleBar window chrome via
/// <c>PrintWindow(..., PW_RENDERFULLCONTENT)</c>, falling back cleanly to
/// <see cref="RenderTargetBitmap"/> composited onto the appropriate Fluent Mica base surface.
/// </summary>
public static class ScreenshotCaptureService
{
    public static async Task CaptureWindowToPngAsync(
        Window window,
        UIElement rootElement,
        string outputPath,
        bool isDarkTheme)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(outputPath)!);
        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(window);

        if (TryCaptureViaPrintWindow(hwnd, out byte[]? bgraPixels, out int width, out int height) &&
            bgraPixels is not null &&
            HasVisibleContent(bgraPixels))
        {
            await SaveBgraToPngAsync(bgraPixels, (uint)width, (uint)height, outputPath);
            return;
        }

        // Graceful fallback: RenderTargetBitmap composited over Fluent Mica base fill
        var rtb = new RenderTargetBitmap();
        await rtb.RenderAsync(rootElement);
        IBuffer pixelBuffer = await rtb.GetPixelsAsync();
        byte[] raw = pixelBuffer.ToArray();

        byte bgR = isDarkTheme ? (byte)0x20 : (byte)0xF3;
        byte bgG = isDarkTheme ? (byte)0x20 : (byte)0xF3;
        byte bgB = isDarkTheme ? (byte)0x20 : (byte)0xF3;

        for (int i = 0; i + 3 < raw.Length; i += 4)
        {
            byte b = raw[i];
            byte g = raw[i + 1];
            byte r = raw[i + 2];
            byte a = raw[i + 3];
            int invA = 255 - a;
            raw[i] = (byte)Math.Min(255, b + (bgB * invA + 127) / 255);
            raw[i + 1] = (byte)Math.Min(255, g + (bgG * invA + 127) / 255);
            raw[i + 2] = (byte)Math.Min(255, r + (bgR * invA + 127) / 255);
            raw[i + 3] = 255;
        }

        await SaveBgraToPngAsync(raw, (uint)rtb.PixelWidth, (uint)rtb.PixelHeight, outputPath);
    }

    private static unsafe bool TryCaptureViaPrintWindow(
        nint hwndRaw,
        out byte[]? pixels,
        out int width,
        out int height)
    {
        pixels = null;
        width = 0;
        height = 0;

        var hwnd = new HWND(hwndRaw);
        if (!PInvoke.GetWindowRect(hwnd, out RECT rect))
        {
            return false;
        }

        width = rect.right - rect.left;
        height = rect.bottom - rect.top;
        if (width <= 0 || height <= 0)
        {
            return false;
        }

        HDC screenDc = PInvoke.GetDC(HWND.Null);
        if (screenDc.IsNull)
        {
            return false;
        }

        HDC memDc = PInvoke.CreateCompatibleDC(screenDc);
        HBITMAP bitmap = HBITMAP.Null;
        HGDIOBJ oldObj = HGDIOBJ.Null;
        try
        {
            if (memDc.IsNull)
            {
                return false;
            }

            bitmap = PInvoke.CreateCompatibleBitmap(screenDc, width, height);
            if (bitmap.IsNull)
            {
                return false;
            }

            oldObj = PInvoke.SelectObject(memDc, new HGDIOBJ(bitmap.Value));
            BOOL ok = PInvoke.PrintWindow(hwnd, memDc, (PRINT_WINDOW_FLAGS)Win32Constants.PW_RENDERFULLCONTENT);
            if (!ok)
            {
                return false;
            }

            var bmi = new BITMAPINFO
            {
                bmiHeader = new BITMAPINFOHEADER
                {
                    biSize = (uint)sizeof(BITMAPINFOHEADER),
                    biWidth = width,
                    biHeight = -height, // Top-down DIB
                    biPlanes = 1,
                    biBitCount = 32,
                    biCompression = Win32Constants.BI_RGB,
                },
            };

            byte[] buffer = new byte[width * height * 4];
            fixed (byte* pBuf = buffer)
            {
                int lines = PInvoke.GetDIBits(
                    memDc,
                    bitmap,
                    0,
                    (uint)height,
                    pBuf,
                    &bmi,
                    DIB_USAGE.DIB_RGB_COLORS);
                if (lines <= 0)
                {
                    return false;
                }
            }

            // Force opaque alpha channel for clean PNG output
            for (int i = 3; i < buffer.Length; i += 4)
            {
                buffer[i] = 255;
            }

            pixels = buffer;
            return true;
        }
        finally
        {
            if (!oldObj.IsNull && !memDc.IsNull)
            {
                PInvoke.SelectObject(memDc, oldObj);
            }
            if (!bitmap.IsNull)
            {
                PInvoke.DeleteObject(new HGDIOBJ(bitmap.Value));
            }
            if (!memDc.IsNull)
            {
                PInvoke.DeleteDC(memDc);
            }
            PInvoke.ReleaseDC(HWND.Null, screenDc);
        }
    }

    private static bool HasVisibleContent(byte[] bgra)
    {
        if (bgra.Length < 16)
        {
            return false;
        }

        byte b0 = bgra[0], g0 = bgra[1], r0 = bgra[2];
        int step = Math.Max(4, (bgra.Length / 4096) & ~3);
        for (int i = 0; i + 3 < bgra.Length; i += step)
        {
            if (bgra[i] != b0 || bgra[i + 1] != g0 || bgra[i + 2] != r0)
            {
                return true;
            }
        }
        return false;
    }

    private static async Task SaveBgraToPngAsync(byte[] bgraPixels, uint width, uint height, string outputPath)
    {
        using var memStream = new InMemoryRandomAccessStream();
        BitmapEncoder encoder = await BitmapEncoder.CreateAsync(BitmapEncoder.PngEncoderId, memStream);
        encoder.SetPixelData(
            BitmapPixelFormat.Bgra8,
            BitmapAlphaMode.Premultiplied,
            width,
            height,
            96.0,
            96.0,
            bgraPixels);
        await encoder.FlushAsync();

        memStream.Seek(0);
        using Stream readStream = memStream.AsStreamForRead();
        await using FileStream fileStream = File.Create(outputPath);
        await readStream.CopyToAsync(fileStream);
    }
}
