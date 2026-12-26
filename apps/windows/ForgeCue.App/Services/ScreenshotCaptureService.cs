using System.Runtime.InteropServices;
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
/// Two-tier Windows 11 full-chrome visual QA capture service for <c>--screenshot-demo</c>:
/// <list type="number">
///   <item>
///     <b>Tier 1 (Live DWM PrintWindow):</b> Captures the real composited HWND via
///     <c>PrintWindow(..., PW_RENDERFULLCONTENT)</c> cropped to <c>DWMWA_EXTENDED_FRAME_BOUNDS</c>
///     with non-blank pixel variance verification (used when interactive DWM is active and no XAML
///     modal popups need separate composition).
///   </item>
///   <item>
///     <b>Tier 2 (High-Fidelity Deterministic Compositor):</b> Renders the live XAML tree via
///     <see cref="RenderTargetBitmap"/> over authentic Bloom-tinted Mica Base / DesktopAcrylic
///     surfaces, composites native Windows 11 caption glyphs (<c>— □ ×</c>) into the reserved
///     titlebar region on <c>MainWindow</c>, composites open XAML popups (<c>ContentDialog</c>)
///     with Fluent smoke scrim, and frames the output with crisp <c>8px</c> anti-aliased DWM
///     rounded corners, <c>1px</c> contour, and soft Fluent Shadow 32 on a clean Bloom-tinted mat.
///   </item>
/// </list>
/// </summary>
public static class ScreenshotCaptureService
{
    private const uint PwRenderFullContent = 0x00000002;
    private const uint DwmwaExtendedFrameBounds = 9;
    private const uint DwmwaWindowCornerPreference = 33;
    private const int DwmwcpRound = 2;
    private const uint BiRgb = 0;
    private const uint DibRgbColors = 0;

    [StructLayout(LayoutKind.Sequential)]
    private struct Win32Rect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfoHeader
    {
        public uint biSize;
        public int biWidth;
        public int biHeight;
        public ushort biPlanes;
        public ushort biBitCount;
        public uint biCompression;
        public uint biSizeImage;
        public int biXPelsPerMeter;
        public int biYPelsPerMeter;
        public uint biClrUsed;
        public uint biClrImportant;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapInfo
    {
        public BitmapInfoHeader bmiHeader;
        public uint bmiColors;
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(nint hwnd, uint dwAttribute, ref int pvAttribute, int cbAttribute);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(nint hwnd, uint dwAttribute, out Win32Rect pvAttribute, int cbAttribute);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetWindowRect(nint hWnd, out Win32Rect lpRect);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool PrintWindow(nint hWnd, nint hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    private static extern nint GetDC(nint hWnd);

    [DllImport("user32.dll")]
    private static extern int ReleaseDC(nint hWnd, nint hDC);

    [DllImport("gdi32.dll")]
    private static extern nint CreateCompatibleDC(nint hdc);

    [DllImport("gdi32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DeleteDC(nint hdc);

    [DllImport("gdi32.dll")]
    private static extern nint CreateCompatibleBitmap(nint hdc, int cx, int cy);

    [DllImport("gdi32.dll")]
    private static extern nint SelectObject(nint hdc, nint h);

    [DllImport("gdi32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DeleteObject(nint ho);

    [DllImport("gdi32.dll")]
    private static extern int GetDIBits(
        nint hdc,
        nint hbm,
        uint start,
        uint cLines,
        [Out] byte[] lpvBits,
        ref BitmapInfo lpbmi,
        uint usage);

    public static async Task WaitForFramesAsync(FrameworkElement root, int frameCount = 6)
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
            await Task.WhenAny(tcs.Task, Task.Delay(600));
        }
        finally
        {
            CompositionTarget.Rendering -= OnRendering;
        }

        root.UpdateLayout();
        await Task.Delay(140);
    }

    public static async Task CaptureWindowToPngAsync(
        Window window,
        UIElement rootElement,
        string outputPath,
        bool isDarkTheme,
        bool isAcrylic = false,
        bool includeCaptionButtons = true,
        bool preferLiveDwm = false,
        bool includeChromeMat = true)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(outputPath)!);

        nint hwnd = WinRT.Interop.WindowNative.GetWindowHandle(window);
        try
        {
            int pref = DwmwcpRound;
            _ = DwmSetWindowAttribute(hwnd, DwmwaWindowCornerPreference, ref pref, sizeof(int));
        }
        catch
        {
            // Ignore on pre-Win11 hosts.
        }

        if (rootElement is FrameworkElement fe)
        {
            await WaitForFramesAsync(fe, frameCount: 6);
        }

        double rasterScale = rootElement.XamlRoot?.RasterizationScale ?? 1.0;
        if (rasterScale <= 0) rasterScale = 1.0;

        bool hasOpenPopups = HasVisiblePopups(rootElement);

        // Tier 1: Optional live DWM PrintWindow capture (opt-in only; disabled by default in
        // --screenshot-demo because disconnected VM/RDP sessions can freeze PrintWindow to frame 0).
        if (preferLiveDwm && !hasOpenPopups && TryCaptureDwmPrintWindow(hwnd, out byte[] dwmPixels, out int dwmW, out int dwmH))
        {
            if (includeChromeMat)
            {
                (byte[] framed, int framedW, int framedH) = FrameWithWin11ChromeMat(
                    dwmPixels, dwmW, dwmH, rasterScale, isDarkTheme, isAcrylic);
                await SaveBgraToPngAsync(framed, (uint)framedW, (uint)framedH, outputPath);
            }
            else
            {
                await SaveBgraToPngAsync(dwmPixels, (uint)dwmW, (uint)dwmH, outputPath);
            }
            return;
        }

        // Tier 2: High-fidelity deterministic compositor (immune to headless/RDP DWM blanking)
        var baseRtb = new RenderTargetBitmap();
        await baseRtb.RenderAsync(rootElement);
        int width = baseRtb.PixelWidth;
        int height = baseRtb.PixelHeight;
        if (width <= 0 || height <= 0)
        {
            throw new InvalidOperationException($"RenderTargetBitmap produced empty frame ({width}x{height}) for {outputPath}");
        }

        byte[] canvas = (await baseRtb.GetPixelsAsync()).ToArray();
        CompositeMaterialBackdrop(canvas, width, height, isDarkTheme, isAcrylic);

        // Draw crisp Windows 11 Minimize / Maximize / Close caption buttons in reserved 138px zone
        if (includeCaptionButtons)
        {
            DrawWindows11CaptionButtons(canvas, width, height, rasterScale, isDarkTheme);
        }

        // Composite open XAML popups (e.g., ContentDialog) back-to-front with Fluent modal smoke scrim
        if (rootElement.XamlRoot is not null)
        {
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
                    else if (!isModalDialog && (popup.HorizontalOffset > 0 || popup.VerticalOffset > 0))
                    {
                        offsetX = (int)Math.Round(popup.HorizontalOffset * rasterScale);
                        offsetY = (int)Math.Round(popup.VerticalOffset * rasterScale);
                    }
                }
                catch
                {
                    if (!isModalDialog && (popup.HorizontalOffset > 0 || popup.VerticalOffset > 0))
                    {
                        offsetX = (int)Math.Round(popup.HorizontalOffset * rasterScale);
                        offsetY = (int)Math.Round(popup.VerticalOffset * rasterScale);
                    }
                }

                if (isModalDialog)
                {
                    (int boxX, int boxY, int boxW, int boxH) = FindOpaqueBoundingBox(popupPixels, pw, ph, alphaThreshold: 220);
                    int dstX = offsetX + boxX;
                    int dstY = offsetY + boxY;
                    double dialogRadius = 8.0 * rasterScale;

                    DrawRoundedRectDropShadow(
                        canvas,
                        width,
                        height,
                        dstX,
                        dstY,
                        boxW,
                        boxH,
                        dialogRadius,
                        shadowOffsetY: 8.0 * rasterScale,
                        shadowSpread: 28.0 * rasterScale,
                        maxShadowAlpha: isDarkTheme ? 0.50 : 0.24);

                    CompositeRoundedModalDialog(
                        canvas,
                        width,
                        height,
                        popupPixels,
                        pw,
                        ph,
                        boxX,
                        boxY,
                        boxW,
                        boxH,
                        dstX,
                        dstY,
                        dialogRadius,
                        rasterScale,
                        isDarkTheme);
                }
                else
                {
                    (int boxX, int boxY, int boxW, int boxH) = FindOpaqueBoundingBox(popupPixels, pw, ph, alphaThreshold: 24);
                    if (boxW < width - 8 || boxH < height - 8)
                    {
                        double flyoutRadius = 8.0 * rasterScale;
                        int pad = (int)Math.Round(6.0 * rasterScale);
                        int plateX = Math.Max(0, offsetX + boxX - pad);
                        int plateY = Math.Max(0, offsetY + boxY - pad);
                        int plateW = Math.Min(width - plateX, boxW + pad * 2);
                        int plateH = Math.Min(height - plateY, boxH + pad * 2);

                        DrawRoundedRectDropShadow(
                            canvas,
                            width,
                            height,
                            plateX,
                            plateY,
                            plateW,
                            plateH,
                            cornerRadius: flyoutRadius,
                            shadowOffsetY: 4.0 * rasterScale,
                            shadowSpread: 16.0 * rasterScale,
                            maxShadowAlpha: isDarkTheme ? 0.36 : 0.16);

                        // RenderTargetBitmap omits AcrylicBrush backdrops on MenuFlyout popups;
                        // paint an authentic Fluent AcrylicFlyout plate beneath the rendered items.
                        DrawRoundedFlyoutPlate(
                            canvas,
                            width,
                            height,
                            plateX,
                            plateY,
                            plateW,
                            plateH,
                            flyoutRadius,
                            rasterScale,
                            isDarkTheme);
                    }

                    AlphaCompositePremultiplied(canvas, width, height, popupPixels, pw, ph, offsetX, offsetY);
                }
            }
        }

        if (includeChromeMat)
        {
            (byte[] finalPixels, int finalW, int finalH) = FrameWithWin11ChromeMat(
                canvas, width, height, rasterScale, isDarkTheme, isAcrylic);
            await SaveBgraToPngAsync(finalPixels, (uint)finalW, (uint)finalH, outputPath);
        }
        else
        {
            await SaveBgraToPngAsync(canvas, (uint)width, (uint)height, outputPath);
        }
    }

    private static bool HasVisiblePopups(UIElement rootElement)
    {
        if (rootElement.XamlRoot is null) return false;
        IReadOnlyList<Popup> popups = VisualTreeHelper.GetOpenPopupsForXamlRoot(rootElement.XamlRoot);
        foreach (Popup p in popups)
        {
            if (p.Child is FrameworkElement fe &&
                fe.Visibility == Visibility.Visible &&
                fe.ActualWidth > 1 &&
                fe.ActualHeight > 1)
            {
                return true;
            }
        }
        return false;
    }

    private static bool TryCaptureDwmPrintWindow(nint hwnd, out byte[] pixels, out int outW, out int outH)
    {
        pixels = [];
        outW = 0;
        outH = 0;

        if (hwnd == 0 || !GetWindowRect(hwnd, out Win32Rect winRect))
        {
            return false;
        }

        int fullW = winRect.Right - winRect.Left;
        int fullH = winRect.Bottom - winRect.Top;
        if (fullW < 100 || fullH < 100)
        {
            return false;
        }

        Win32Rect extRect = winRect;
        if (DwmGetWindowAttribute(hwnd, DwmwaExtendedFrameBounds, out Win32Rect dwmRect, Marshal.SizeOf<Win32Rect>()) == 0)
        {
            if (dwmRect.Right > dwmRect.Left && dwmRect.Bottom > dwmRect.Top)
            {
                extRect = dwmRect;
            }
        }

        nint hdcScreen = GetDC(0);
        if (hdcScreen == 0) return false;

        nint hdcMem = 0;
        nint hBitmap = 0;
        nint hOld = 0;

        try
        {
            hdcMem = CreateCompatibleDC(hdcScreen);
            if (hdcMem == 0) return false;

            hBitmap = CreateCompatibleBitmap(hdcScreen, fullW, fullH);
            if (hBitmap == 0) return false;

            hOld = SelectObject(hdcMem, hBitmap);
            if (!PrintWindow(hwnd, hdcMem, PwRenderFullContent))
            {
                return false;
            }

            byte[] raw = new byte[fullW * fullH * 4];
            var bi = new BitmapInfo
            {
                bmiHeader = new BitmapInfoHeader
                {
                    biSize = (uint)Marshal.SizeOf<BitmapInfoHeader>(),
                    biWidth = fullW,
                    biHeight = -fullH, // top-down BGRA
                    biPlanes = 1,
                    biBitCount = 32,
                    biCompression = BiRgb,
                },
            };

            int lines = GetDIBits(hdcMem, hBitmap, 0, (uint)fullH, raw, ref bi, DibRgbColors);
            if (lines <= 0)
            {
                return false;
            }

            // Crop to visible DWM extended frame bounds (strips invisible Win11 resize borders)
            int cropX = Math.Clamp(extRect.Left - winRect.Left, 0, fullW - 1);
            int cropY = Math.Clamp(extRect.Top - winRect.Top, 0, fullH - 1);
            int cropW = Math.Clamp(extRect.Right - extRect.Left, 1, fullW - cropX);
            int cropH = Math.Clamp(extRect.Bottom - extRect.Top, 1, fullH - cropY);

            byte[] cropped = new byte[cropW * cropH * 4];
            for (int y = 0; y < cropH; y++)
            {
                int srcRow = ((y + cropY) * fullW + cropX) * 4;
                int dstRow = y * cropW * 4;
                System.Buffer.BlockCopy(raw, srcRow, cropped, dstRow, cropW * 4);
                for (int x = 0; x < cropW; x++)
                {
                    cropped[dstRow + x * 4 + 3] = 255;
                }
            }

            // Validate non-blank frame integrity (guards against disconnected RDP / Session 0 black frames)
            if (!HasHealthyPixelVariance(cropped, cropW, cropH))
            {
                return false;
            }

            pixels = cropped;
            outW = cropW;
            outH = cropH;
            return true;
        }
        catch
        {
            return false;
        }
        finally
        {
            if (hOld != 0 && hdcMem != 0) SelectObject(hdcMem, hOld);
            if (hBitmap != 0) DeleteObject(hBitmap);
            if (hdcMem != 0) DeleteDC(hdcMem);
            ReleaseDC(0, hdcScreen);
        }
    }

    private static bool HasHealthyPixelVariance(byte[] bgra, int width, int height)
    {
        bool[] buckets = new bool[32];
        int nonBlack = 0;
        int sampled = 0;
        int stepX = Math.Max(1, width / 40);
        int stepY = Math.Max(1, height / 40);

        for (int y = height / 10; y < height - height / 10; y += stepY)
        {
            for (int x = width / 10; x < width - width / 10; x += stepX)
            {
                int idx = (y * width + x) * 4;
                byte b = bgra[idx];
                byte g = bgra[idx + 1];
                byte r = bgra[idx + 2];
                sampled++;
                if (r > 6 || g > 6 || b > 6) nonBlack++;
                int lum = (r * 77 + g * 150 + b * 29) >> 8;
                buckets[Math.Clamp(lum >> 3, 0, 31)] = true;
            }
        }

        int distinctBuckets = 0;
        for (int i = 0; i < buckets.Length; i++)
        {
            if (buckets[i]) distinctBuckets++;
        }

        return sampled > 0 && nonBlack > sampled / 10 && distinctBuckets >= 6;
    }

    private static void CompositeMaterialBackdrop(
        byte[] canvas,
        int width,
        int height,
        bool isDarkTheme,
        bool isAcrylic)
    {
        for (int y = 0; y < height; y++)
        {
            double ty = height > 1 ? (double)y / (height - 1) : 0.0;

            for (int x = 0; x < width; x++)
            {
                double tx = width > 1 ? (double)x / (width - 1) : 0.0;
                double baseR, baseG, baseB;

                if (isAcrylic)
                {
                    // Softly blurred Windows 11 Bloom desktop gradient blended under authentic
                    // DesktopAcrylic luminosity tint (~74% tint + subtle ~1.5% acrylic grain)
                    double dx1 = (tx - 0.28) / 0.58;
                    double dy1 = (ty - 0.32) / 0.48;
                    double lobe1 = Math.Exp(-(dx1 * dx1 + dy1 * dy1) * 1.45);

                    double dx2 = (tx - 0.78) / 0.52;
                    double dy2 = (ty - 0.74) / 0.45;
                    double lobe2 = Math.Exp(-(dx2 * dx2 + dy2 * dy2) * 1.65);

                    if (isDarkTheme)
                    {
                        // Blurred Dark Bloom wallpaper (deep midnight navy + royal sapphire/violet petals)
                        double wallR = 0x0A + 16.0 * lobe1 + 36.0 * lobe2 + 8.0 * ty;
                        double wallG = 0x13 + 46.0 * lobe1 + 26.0 * lobe2 + 6.0 * tx;
                        double wallB = 0x26 + 98.0 * lobe1 + 84.0 * lobe2;

                        // ~72% DesktopAcrylic dark tint (#24262C) over blurred Bloom wallpaper
                        const double tintAlpha = 0.72;
                        baseR = 0x24 * tintAlpha + wallR * (1.0 - tintAlpha);
                        baseG = 0x26 * tintAlpha + wallG * (1.0 - tintAlpha);
                        baseB = 0x2C * tintAlpha + wallB * (1.0 - tintAlpha);
                    }
                    else
                    {
                        // Blurred Light Bloom wallpaper (luminous sky blue + soft periwinkle petals)
                        double wallR = 0xD8 - 44.0 * lobe1 - 14.0 * lobe2 + 12.0 * ty;
                        double wallG = 0xE6 - 24.0 * lobe1 - 22.0 * lobe2 + 8.0 * ty;
                        double wallB = 0xF8 + 4.0 * lobe1 - 6.0 * lobe2;

                        // ~70% DesktopAcrylic light tint (#F7F9FC) over blurred Bloom wallpaper
                        const double tintAlpha = 0.70;
                        baseR = 0xF7 * tintAlpha + wallR * (1.0 - tintAlpha);
                        baseG = 0xF9 * tintAlpha + wallG * (1.0 - tintAlpha);
                        baseB = 0xFC * tintAlpha + wallB * (1.0 - tintAlpha);
                    }
                }
                else if (isDarkTheme)
                {
                    // Mica Base Dark: subtle Windows 11 Bloom tint #1E2025 -> #202020
                    baseR = 0x1E + 2.0 * ty;
                    baseG = 0x20;
                    baseB = 0x25 - 5.0 * ty;
                }
                else
                {
                    // Mica Base Light: subtle Windows 11 Bloom tint #EFF4F9 -> #F3F3F3
                    baseR = 0xEF + 4.0 * ty;
                    baseG = 0xF4 - 1.0 * ty;
                    baseB = 0xF9 - 6.0 * ty;
                }

                int i = (y * width + x) * 4;
                int grain = 0;
                if (isAcrylic)
                {
                    uint hash = (uint)(x * 374761393 + y * 668265263);
                    hash = (hash ^ (hash >> 13)) * 1274126177u;
                    grain = (int)((hash >> 28) & 15u) - 7; // subtle ~1.5% acrylic luminance noise
                    grain /= 2;
                }

                int bgR = Math.Clamp((int)Math.Round(baseR) + grain, 0, 255);
                int bgG = Math.Clamp((int)Math.Round(baseG) + grain, 0, 255);
                int bgB = Math.Clamp((int)Math.Round(baseB) + grain, 0, 255);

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
        }
    }

    /// <summary>
    /// Draws authentic Windows 11 <c>46x32</c> DIP Minimize (<c>—</c>), Maximize (<c>□</c>), and
    /// Close (<c>×</c>) caption glyphs in the top-right <c>138px</c> reserved titlebar zone.
    /// </summary>
    private static void DrawWindows11CaptionButtons(
        byte[] canvas,
        int width,
        int height,
        double scale,
        bool isDarkTheme)
    {
        int btnW = (int)Math.Round(46 * scale);
        int btnH = (int)Math.Round(32 * scale);
        int glyphSize = Math.Max(8, (int)Math.Round(10 * scale));
        int stroke = Math.Max(1, (int)Math.Round(1.0 * scale));

        if (width < btnW * 3 + 16 || height < btnH + 8) return;

        byte fgR = isDarkTheme ? (byte)255 : (byte)28;
        byte fgG = isDarkTheme ? (byte)255 : (byte)28;
        byte fgB = isDarkTheme ? (byte)255 : (byte)28;
        double fgAlpha = isDarkTheme ? 0.92 : 0.86;

        int cy = btnH / 2;

        // 1. Minimize (—) in slot 0
        int minCx = width - btnW * 3 + btnW / 2;
        int half = glyphSize / 2;
        for (int dy = 0; dy < stroke; dy++)
        {
            for (int x = minCx - half; x <= minCx + half; x++)
            {
                BlendPixel(canvas, width, height, x, cy + dy, fgR, fgG, fgB, fgAlpha);
            }
        }

        // 2. Maximize (□) in slot 1
        int maxCx = width - btnW * 2 + btnW / 2;
        int x0 = maxCx - half;
        int x1 = maxCx + half;
        int y0 = cy - half;
        int y1 = cy + half;
        for (int t = 0; t < stroke; t++)
        {
            for (int x = x0; x <= x1; x++)
            {
                BlendPixel(canvas, width, height, x, y0 + t, fgR, fgG, fgB, fgAlpha);
                BlendPixel(canvas, width, height, x, y1 - t, fgR, fgG, fgB, fgAlpha);
            }
            for (int y = y0 + stroke; y <= y1 - stroke; y++)
            {
                BlendPixel(canvas, width, height, x0 + t, y, fgR, fgG, fgB, fgAlpha);
                BlendPixel(canvas, width, height, x1 - t, y, fgR, fgG, fgB, fgAlpha);
            }
        }

        // 3. Close (×) in slot 2 with anti-aliased diagonals
        int closeCx = width - btnW + btnW / 2;
        double halfD = glyphSize / 2.0;
        DrawAntiAliasedLine(canvas, width, height, closeCx - halfD, cy - halfD, closeCx + halfD, cy + halfD, fgR, fgG, fgB, fgAlpha, stroke);
        DrawAntiAliasedLine(canvas, width, height, closeCx + halfD, cy - halfD, closeCx - halfD, cy + halfD, fgR, fgG, fgB, fgAlpha, stroke);
    }

    private static void DrawAntiAliasedLine(
        byte[] canvas,
        int width,
        int height,
        double x0,
        double y0,
        double x1,
        double y1,
        byte r,
        byte g,
        byte b,
        double alpha,
        int thickness)
    {
        double dx = x1 - x0;
        double dy = y1 - y0;
        double len = Math.Sqrt(dx * dx + dy * dy);
        if (len < 0.001) return;

        int minX = Math.Max(0, (int)Math.Floor(Math.Min(x0, x1)) - thickness - 1);
        int maxX = Math.Min(width - 1, (int)Math.Ceiling(Math.Max(x0, x1)) + thickness + 1);
        int minY = Math.Max(0, (int)Math.Floor(Math.Min(y0, y1)) - thickness - 1);
        int maxY = Math.Min(height - 1, (int)Math.Ceiling(Math.Max(y0, y1)) + thickness + 1);
        double halfThick = thickness * 0.5;

        for (int py = minY; py <= maxY; py++)
        {
            for (int px = minX; px <= maxX; px++)
            {
                double t = Math.Clamp(((px - x0) * dx + (py - y0) * dy) / (len * len), 0.0, 1.0);
                double projX = x0 + t * dx;
                double projY = y0 + t * dy;
                double dist = Math.Sqrt((px - projX) * (px - projX) + (py - projY) * (py - projY));
                double cov = Math.Clamp(halfThick + 0.65 - dist, 0.0, 1.0);
                if (cov > 0.01)
                {
                    BlendPixel(canvas, width, height, px, py, r, g, b, alpha * cov);
                }
            }
        }
    }

    private static void BlendPixel(
        byte[] canvas,
        int width,
        int height,
        int x,
        int y,
        byte r,
        byte g,
        byte b,
        double alpha)
    {
        if (x < 0 || x >= width || y < 0 || y >= height || alpha <= 0.0) return;
        int i = (y * width + x) * 4;
        double inv = 1.0 - alpha;
        canvas[i] = (byte)Math.Clamp((int)Math.Round(b * alpha + canvas[i] * inv), 0, 255);
        canvas[i + 1] = (byte)Math.Clamp((int)Math.Round(g * alpha + canvas[i + 1] * inv), 0, 255);
        canvas[i + 2] = (byte)Math.Clamp((int)Math.Round(r * alpha + canvas[i + 2] * inv), 0, 255);
        canvas[i + 3] = 255;
    }

    /// <summary>
    /// Frames the window image with true anti-aliased <c>8px</c> Windows 11 DWM rounded corners,
    /// <c>1px</c> Fluent surface contour stroke, and subtle Fluent Shadow 32 over a clean
    /// Bloom-tinted Light/Dark presentation mat.
    /// </summary>
    private static (byte[] Pixels, int Width, int Height) FrameWithWin11ChromeMat(
        byte[] winBgra,
        int winW,
        int winH,
        double scale,
        bool isDarkTheme,
        bool isAcrylic)
    {
        int pad = Math.Max(16, (int)Math.Round(24 * scale));
        int outW = winW + pad * 2;
        int outH = winH + pad * 2;
        byte[] outBuf = new byte[outW * outH * 4];

        double cornerRadius = 8.0 * scale;
        double shadowOffsetY = 8.0 * scale;
        double shadowSpread = 22.0 * scale;
        double maxShadowAlpha = isDarkTheme ? 0.34 : 0.14;

        // 1. Paint subtle Windows 11 Bloom-tinted desktop presentation mat + Fluent Shadow 32
        for (int y = 0; y < outH; y++)
        {
            double ty = outH > 1 ? (double)y / (outH - 1) : 0.0;
            for (int x = 0; x < outW; x++)
            {
                double tx = outW > 1 ? (double)x / (outW - 1) : 0.0;
                double matR, matG, matB;
                if (isDarkTheme)
                {
                    matR = 0x10 + 10.0 * tx + 6.0 * ty;
                    matG = 0x15 + 12.0 * tx + 8.0 * ty;
                    matB = 0x22 + 18.0 * tx + 10.0 * ty;
                }
                else
                {
                    matR = 0xDE + 12.0 * tx + 6.0 * ty;
                    matG = 0xE7 + 9.0 * tx + 6.0 * ty;
                    matB = 0xF5 - 4.0 * tx + 4.0 * ty;
                }

                // Signed distance to shadow rounded-rect (shifted down by shadowOffsetY).
                // Clamping negative interior distances eliminates the unshadowed band below the window.
                double sdx = SignedDistanceRoundedRect(
                    x - (pad + winW * 0.5),
                    y - (pad + shadowOffsetY + winH * 0.5),
                    winW * 0.5,
                    winH * 0.5,
                    cornerRadius);

                double clampedSdx = Math.Max(0.0, sdx);
                if (clampedSdx < shadowSpread)
                {
                    double t = 1.0 - (clampedSdx / shadowSpread);
                    double sa = maxShadowAlpha * t * t * t;
                    double keep = 1.0 - sa;
                    matR *= keep;
                    matG *= keep;
                    matB *= keep;
                }

                int oi = (y * outW + x) * 4;
                outBuf[oi] = (byte)Math.Clamp((int)Math.Round(matB), 0, 255);
                outBuf[oi + 1] = (byte)Math.Clamp((int)Math.Round(matG), 0, 255);
                outBuf[oi + 2] = (byte)Math.Clamp((int)Math.Round(matR), 0, 255);
                outBuf[oi + 3] = 255;
            }
        }

        // 2. Composite window interior clipped to anti-aliased 8px rounded corners + 1px DWM contour
        byte borderR = isDarkTheme ? (byte)0x55 : (byte)0x75;
        byte borderG = isDarkTheme ? (byte)0x58 : (byte)0x75;
        byte borderB = isDarkTheme ? (byte)0x60 : (byte)0x75;
        double borderAlpha = isDarkTheme ? (isAcrylic ? 0.42 : 0.34) : 0.24;

        double halfW = winW * 0.5;
        double halfH = winH * 0.5;
        double borderThickness = Math.Max(1.0, 1.0 * scale);

        for (int wy = 0; wy < winH; wy++)
        {
            int oy = wy + pad;
            for (int wx = 0; wx < winW; wx++)
            {
                int ox = wx + pad;
                double sdf = SignedDistanceRoundedRect(
                    wx + 0.5 - halfW,
                    wy + 0.5 - halfH,
                    halfW,
                    halfH,
                    cornerRadius);

                if (sdf > 0.75) continue;

                double coverage = Math.Clamp(0.5 - sdf, 0.0, 1.0);
                int wi = (wy * winW + wx) * 4;
                int oi = (oy * outW + ox) * 4;

                double wr = winBgra[wi + 2];
                double wg = winBgra[wi + 1];
                double wb = winBgra[wi];

                // Apply 1px DWM contour near the outer perimeter
                if (sdf > -borderThickness)
                {
                    double bMix = borderAlpha * Math.Clamp((sdf + borderThickness) / borderThickness, 0.0, 1.0);
                    wr = wr * (1.0 - bMix) + borderR * bMix;
                    wg = wg * (1.0 - bMix) + borderG * bMix;
                    wb = wb * (1.0 - bMix) + borderB * bMix;
                }

                double inv = 1.0 - coverage;
                outBuf[oi] = (byte)Math.Clamp((int)Math.Round(wb * coverage + outBuf[oi] * inv), 0, 255);
                outBuf[oi + 1] = (byte)Math.Clamp((int)Math.Round(wg * coverage + outBuf[oi + 1] * inv), 0, 255);
                outBuf[oi + 2] = (byte)Math.Clamp((int)Math.Round(wr * coverage + outBuf[oi + 2] * inv), 0, 255);
                outBuf[oi + 3] = 255;
            }
        }

        return (outBuf, outW, outH);
    }

    private static double SignedDistanceRoundedRect(double px, double py, double bx, double by, double r)
    {
        double qx = Math.Abs(px) - (bx - r);
        double qy = Math.Abs(py) - (by - r);
        double ox = Math.Max(qx, 0.0);
        double oy = Math.Max(qy, 0.0);
        return Math.Sqrt(ox * ox + oy * oy) + Math.Min(Math.Max(qx, qy), 0.0) - r;
    }

    private static (int X, int Y, int Width, int Height) FindOpaqueBoundingBox(
        byte[] bgra,
        int width,
        int height,
        byte alphaThreshold)
    {
        int minX = width;
        int minY = height;
        int maxX = -1;
        int maxY = -1;

        for (int y = 0; y < height; y++)
        {
            int row = y * width * 4;
            for (int x = 0; x < width; x++)
            {
                if (bgra[row + x * 4 + 3] >= alphaThreshold)
                {
                    if (x < minX) minX = x;
                    if (x > maxX) maxX = x;
                    if (y < minY) minY = y;
                    if (y > maxY) maxY = y;
                }
            }
        }

        if (maxX < minX || maxY < minY)
        {
            return (0, 0, width, height);
        }

        return (minX, minY, maxX - minX + 1, maxY - minY + 1);
    }

    private static void DrawRoundedRectDropShadow(
        byte[] canvas,
        int canvasW,
        int canvasH,
        int rectX,
        int rectY,
        int rectW,
        int rectH,
        double cornerRadius,
        double shadowOffsetY,
        double shadowSpread,
        double maxShadowAlpha)
    {
        int spreadInt = (int)Math.Ceiling(shadowSpread) + 2;
        int offsetYInt = (int)Math.Ceiling(shadowOffsetY);
        int minX = Math.Max(0, rectX - spreadInt);
        int maxX = Math.Min(canvasW - 1, rectX + rectW + spreadInt);
        int minY = Math.Max(0, rectY - spreadInt);
        int maxY = Math.Min(canvasH - 1, rectY + rectH + offsetYInt + spreadInt);

        double centerX = rectX + rectW * 0.5;
        double centerY = rectY + shadowOffsetY + rectH * 0.5;
        double halfW = rectW * 0.5;
        double halfH = rectH * 0.5;

        for (int y = minY; y <= maxY; y++)
        {
            for (int x = minX; x <= maxX; x++)
            {
                double sdx = SignedDistanceRoundedRect(x - centerX, y - centerY, halfW, halfH, cornerRadius);
                double clampedSdx = Math.Max(0.0, sdx);
                if (clampedSdx >= shadowSpread) continue;

                double t = 1.0 - (clampedSdx / shadowSpread);
                double sa = maxShadowAlpha * t * t * t;
                double keep = 1.0 - sa;
                int ci = (y * canvasW + x) * 4;
                canvas[ci] = (byte)Math.Clamp((int)Math.Round(canvas[ci] * keep), 0, 255);
                canvas[ci + 1] = (byte)Math.Clamp((int)Math.Round(canvas[ci + 1] * keep), 0, 255);
                canvas[ci + 2] = (byte)Math.Clamp((int)Math.Round(canvas[ci + 2] * keep), 0, 255);
            }
        }
    }

    private static void CompositeRoundedModalDialog(
        byte[] canvas,
        int canvasW,
        int canvasH,
        byte[] popupPixels,
        int popupW,
        int popupH,
        int boxX,
        int boxY,
        int boxW,
        int boxH,
        int dstX,
        int dstY,
        double cornerRadius,
        double rasterScale,
        bool isDarkTheme)
    {
        byte strokeR = isDarkTheme ? (byte)0x55 : (byte)0x75;
        byte strokeG = isDarkTheme ? (byte)0x58 : (byte)0x75;
        byte strokeB = isDarkTheme ? (byte)0x60 : (byte)0x75;
        double strokeAlpha = isDarkTheme ? 0.48 : 0.28;
        double borderThickness = Math.Max(1.0, 1.0 * rasterScale);

        double halfW = boxW * 0.5;
        double halfH = boxH * 0.5;

        for (int ly = 0; ly < boxH; ly++)
        {
            int dy = dstY + ly;
            int sy = boxY + ly;
            if (dy < 0 || dy >= canvasH || sy < 0 || sy >= popupH) continue;

            for (int lx = 0; lx < boxW; lx++)
            {
                int dx = dstX + lx;
                int sx = boxX + lx;
                if (dx < 0 || dx >= canvasW || sx < 0 || sx >= popupW) continue;

                double sdf = SignedDistanceRoundedRect(lx + 0.5 - halfW, ly + 0.5 - halfH, halfW, halfH, cornerRadius);
                if (sdf > 0.75) continue;

                double maskCov = Math.Clamp(0.5 - sdf, 0.0, 1.0);
                int si = (sy * popupW + sx) * 4;
                byte sa = popupPixels[si + 3];
                if (sa == 0) continue;

                double srcAlpha = sa / 255.0;
                double sr = Math.Min(255.0, popupPixels[si + 2] / srcAlpha);
                double sg = Math.Min(255.0, popupPixels[si + 1] / srcAlpha);
                double sb = Math.Min(255.0, popupPixels[si] / srcAlpha);

                if (sdf > -borderThickness)
                {
                    double bMix = strokeAlpha * Math.Clamp((sdf + borderThickness) / borderThickness, 0.0, 1.0);
                    sr = sr * (1.0 - bMix) + strokeR * bMix;
                    sg = sg * (1.0 - bMix) + strokeG * bMix;
                    sb = sb * (1.0 - bMix) + strokeB * bMix;
                }

                double cov = maskCov * srcAlpha;
                double inv = 1.0 - cov;
                int di = (dy * canvasW + dx) * 4;
                canvas[di] = (byte)Math.Clamp((int)Math.Round(sb * cov + canvas[di] * inv), 0, 255);
                canvas[di + 1] = (byte)Math.Clamp((int)Math.Round(sg * cov + canvas[di + 1] * inv), 0, 255);
                canvas[di + 2] = (byte)Math.Clamp((int)Math.Round(sr * cov + canvas[di + 2] * inv), 0, 255);
                canvas[di + 3] = 255;
            }
        }
    }

    private static void DrawRoundedFlyoutPlate(
        byte[] canvas,
        int canvasW,
        int canvasH,
        int dstX,
        int dstY,
        int boxW,
        int boxH,
        double cornerRadius,
        double rasterScale,
        bool isDarkTheme)
    {
        byte fillR = isDarkTheme ? (byte)0x2C : (byte)0xFA;
        byte fillG = isDarkTheme ? (byte)0x2C : (byte)0xFA;
        byte fillB = isDarkTheme ? (byte)0x2E : (byte)0xFC;
        double fillAlpha = isDarkTheme ? 0.96 : 0.96;

        byte strokeR = isDarkTheme ? (byte)0x55 : (byte)0x75;
        byte strokeG = isDarkTheme ? (byte)0x58 : (byte)0x75;
        byte strokeB = isDarkTheme ? (byte)0x60 : (byte)0x75;
        double strokeAlpha = isDarkTheme ? 0.45 : 0.24;
        double borderThickness = Math.Max(1.0, 1.0 * rasterScale);

        double halfW = boxW * 0.5;
        double halfH = boxH * 0.5;

        for (int ly = 0; ly < boxH; ly++)
        {
            int dy = dstY + ly;
            if (dy < 0 || dy >= canvasH) continue;

            for (int lx = 0; lx < boxW; lx++)
            {
                int dx = dstX + lx;
                if (dx < 0 || dx >= canvasW) continue;

                double sdf = SignedDistanceRoundedRect(lx + 0.5 - halfW, ly + 0.5 - halfH, halfW, halfH, cornerRadius);
                if (sdf > 0.75) continue;

                double maskCov = Math.Clamp(0.5 - sdf, 0.0, 1.0);
                double sr = fillR;
                double sg = fillG;
                double sb = fillB;

                if (sdf > -borderThickness)
                {
                    double bMix = strokeAlpha * Math.Clamp((sdf + borderThickness) / borderThickness, 0.0, 1.0);
                    sr = sr * (1.0 - bMix) + strokeR * bMix;
                    sg = sg * (1.0 - bMix) + strokeG * bMix;
                    sb = sb * (1.0 - bMix) + strokeB * bMix;
                }

                double cov = maskCov * fillAlpha;
                double inv = 1.0 - cov;
                int di = (dy * canvasW + dx) * 4;
                canvas[di] = (byte)Math.Clamp((int)Math.Round(sb * cov + canvas[di] * inv), 0, 255);
                canvas[di + 1] = (byte)Math.Clamp((int)Math.Round(sg * cov + canvas[di + 1] * inv), 0, 255);
                canvas[di + 2] = (byte)Math.Clamp((int)Math.Round(sr * cov + canvas[di + 2] * inv), 0, 255);
                canvas[di + 3] = 255;
            }
        }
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
