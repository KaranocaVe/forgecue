using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Windows.Foundation;
using Windows.Graphics.Imaging;
using Windows.Storage.Streams;

namespace ForgeCue.App.Services;

/// <summary>
/// Deterministic WinUI 3 visual QA capture for <c>--screenshot-demo</c>.
/// Rasterizes the live XAML visual tree directly via <see cref="RenderTargetBitmap"/>
/// (immune to disconnected/locked DWM swapchain stalls), composites authentic Fluent 2
/// Mica / DesktopAcrylic base surfaces underneath, and alpha-blends any open popups
/// (such as <c>ContentDialog</c>) on top with a Fluent modal smoke backdrop.
/// </summary>
public static class ScreenshotCaptureService
{
    public static async Task WaitForFramesAsync(FrameworkElement root, int frameCount = 4)
    {
        root.UpdateLayout();

        var tcs = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        int remaining = Math.Max(1, frameCount);

        void OnRendering(object? sender, object e)
        {
            if (--remaining <= 0)
            {
                CompositionTarget.Rendering -= OnRendering;
                tcs.TrySetResult(true);
            }
        }

        CompositionTarget.Rendering += OnRendering;
        try
        {
            await Task.WhenAny(tcs.Task, Task.Delay(450));
        }
        finally
        {
            CompositionTarget.Rendering -= OnRendering;
        }

        root.UpdateLayout();
        await Task.Delay(120);
    }

    public static async Task CaptureWindowToPngAsync(
        Window window,
        UIElement rootElement,
        string outputPath,
        bool isDarkTheme,
        bool isAcrylic = false)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(outputPath)!);

        if (rootElement is FrameworkElement fe)
        {
            await WaitForFramesAsync(fe, frameCount: 4);
        }

        var baseRtb = new RenderTargetBitmap();
        await baseRtb.RenderAsync(rootElement);
        int width = baseRtb.PixelWidth;
        int height = baseRtb.PixelHeight;
        if (width <= 0 || height <= 0)
        {
            throw new InvalidOperationException($"RenderTargetBitmap produced empty frame ({width}x{height}) for {outputPath}");
        }

        byte[] canvas = (await baseRtb.GetPixelsAsync()).ToArray();

        // Composite authentic Windows 11 Mica Base or DesktopAcrylic surface behind transparent pixels
        byte bgR = isDarkTheme ? (isAcrylic ? (byte)0x2B : (byte)0x20) : (isAcrylic ? (byte)0xF7 : (byte)0xF3);
        byte bgG = bgR;
        byte bgB = isDarkTheme ? (isAcrylic ? (byte)0x2D : (byte)0x20) : (isAcrylic ? (byte)0xF9 : (byte)0xF3);

        for (int i = 0; i + 3 < canvas.Length; i += 4)
        {
            byte b = canvas[i];
            byte g = canvas[i + 1];
            byte r = canvas[i + 2];
            byte a = canvas[i + 3];
            int invA = 255 - a;
            canvas[i] = (byte)Math.Min(255, b + (bgB * invA + 127) / 255);
            canvas[i + 1] = (byte)Math.Min(255, g + (bgG * invA + 127) / 255);
            canvas[i + 2] = (byte)Math.Min(255, r + (bgR * invA + 127) / 255);
            canvas[i + 3] = 255;
        }

        // Composite open XAML popups (e.g., ContentDialog) back-to-front
        if (rootElement.XamlRoot is not null)
        {
            double rasterScale = rootElement.XamlRoot.RasterizationScale;
            if (rasterScale <= 0) rasterScale = 1.0;

            IReadOnlyList<Popup> popups = VisualTreeHelper.GetOpenPopupsForXamlRoot(rootElement.XamlRoot);
            for (int idx = popups.Count - 1; idx >= 0; idx--)
            {
                Popup popup = popups[idx];
                if (popup.Child is not FrameworkElement popupChild ||
                    popupChild.Visibility != Visibility.Visible ||
                    popupChild.ActualWidth <= 1 ||
                    popupChild.ActualHeight <= 1)
                {
                    continue;
                }

                popupChild.UpdateLayout();

                bool isModalDialog = !popup.IsLightDismissEnabled;
                if (isModalDialog)
                {
                    // Fluent 2 SmokeFillColorDefaultBrush modal scrim
                    double scrimAlpha = isDarkTheme ? 0.45 : 0.30;
                    double keep = 1.0 - scrimAlpha;
                    for (int i = 0; i + 3 < canvas.Length; i += 4)
                    {
                        canvas[i] = (byte)(canvas[i] * keep);
                        canvas[i + 1] = (byte)(canvas[i + 1] * keep);
                        canvas[i + 2] = (byte)(canvas[i + 2] * keep);
                    }
                }

                var popupRtb = new RenderTargetBitmap();
                await popupRtb.RenderAsync(popupChild);
                int pw = popupRtb.PixelWidth;
                int ph = popupRtb.PixelHeight;
                if (pw <= 0 || ph <= 0) continue;

                byte[] popupPixels = (await popupRtb.GetPixelsAsync()).ToArray();

                int offsetX = (width - pw) / 2;
                int offsetY = (height - ph) / 2;
                try
                {
                    GeneralTransform gt = popupChild.TransformToVisual(rootElement);
                    Point pt = gt.TransformPoint(new Point(0, 0));
                    int tx = (int)Math.Round(pt.X * rasterScale);
                    int ty = (int)Math.Round(pt.Y * rasterScale);
                    if (tx > 0 || ty > 0 || (pw >= width - 4 && ph >= height - 4))
                    {
                        offsetX = tx;
                        offsetY = ty;
                    }
                }
                catch
                {
                    // Keep centered fallback when popup is in a separate visual branch.
                }

                AlphaCompositePremultiplied(canvas, width, height, popupPixels, pw, ph, offsetX, offsetY);
            }
        }

        await SaveBgraToPngAsync(canvas, (uint)width, (uint)height, outputPath);
    }

    private static void AlphaCompositePremultiplied(
        byte[] dst,
        int dstW,
        int dstH,
        byte[] src,
        int srcW,
        int srcH,
        int offsetX,
        int offsetY)
    {
        for (int sy = 0; sy < srcH; sy++)
        {
            int dy = sy + offsetY;
            if (dy < 0 || dy >= dstH) continue;

            for (int sx = 0; sx < srcW; sx++)
            {
                int dx = sx + offsetX;
                if (dx < 0 || dx >= dstW) continue;

                int si = (sy * srcW + sx) * 4;
                int di = (dy * dstW + dx) * 4;
                byte sa = src[si + 3];
                if (sa == 0) continue;

                if (sa == 255)
                {
                    dst[di] = src[si];
                    dst[di + 1] = src[si + 1];
                    dst[di + 2] = src[si + 2];
                    dst[di + 3] = 255;
                }
                else
                {
                    int inv = 255 - sa;
                    dst[di] = (byte)Math.Min(255, src[si] + (dst[di] * inv + 127) / 255);
                    dst[di + 1] = (byte)Math.Min(255, src[si + 1] + (dst[di + 1] * inv + 127) / 255);
                    dst[di + 2] = (byte)Math.Min(255, src[si + 2] + (dst[di + 2] * inv + 127) / 255);
                    dst[di + 3] = 255;
                }
            }
        }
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
