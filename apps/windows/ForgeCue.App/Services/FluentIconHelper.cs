using System.Globalization;
#if FORGECUE_DEMO_HARNESS
using System.Text.RegularExpressions;
#endif
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Windows.UI;
using Windows.UI.ViewManagement;

namespace ForgeCue.App.Services;

/// <summary>
/// Fluent 2 iconography, 15 distinct 16x16 provider vector glyphs, semantic Light/Dark brush
/// resolution, WCAG label contrast clamping, and display-name sanitization helpers verified
/// against Microsoft's Segoe Fluent Icons table and <c>microsoft/fluentui-system-icons</c> (MIT).
/// </summary>
public static partial class FluentIconHelper
{
    // Verified MIT Fluent 2 16x16 Regular path geometries
    public const string BranchRequest16 =
        "M13 10.05V5.5C13 4.12 11.88 3 10.5 3H8.71L9.85 1.85C10.05 1.66 10.05 1.34 9.85 1.15C9.66 0.95 9.34 0.95 9.15 1.15L7.15 3.15C6.95 3.34 6.95 3.66 7.15 3.85L9.15 5.85C9.34 6.05 9.66 6.05 9.85 5.85C10.05 5.66 10.05 5.34 9.85 5.15L8.71 4H10.5C11.33 4 12 4.67 12 5.5V10.05C10.86 10.28 10 11.29 10 12.5C10 13.88 11.12 15 12.5 15C13.88 15 15 13.88 15 12.5C15 11.29 14.14 10.28 13 10.05ZM12.5 14C11.67 14 11 13.33 11 12.5C11 11.67 11.67 11 12.5 11C13.33 11 14 11.67 14 12.5C14 13.33 13.33 14 12.5 14ZM6 3.5C6 2.12 4.88 1 3.5 1C2.12 1 1 2.12 1 3.5C1 4.71 1.86 5.72 3 5.95V10.051C1.86 10.283 1 11.293 1 12.5C1 13.879 2.122 15 3.5 15C4.878 15 6 13.879 6 12.5C6 11.292 5.14 10.283 4 10.051V5.95C5.14 5.72 6 4.71 6 3.5ZM2 3.5C2 2.67 2.67 2 3.5 2C4.33 2 5 2.67 5 3.5C5 4.33 4.33 5 3.5 5C2.67 5 2 4.33 2 3.5ZM5 12.5C5 13.327 4.327 14 3.5 14C2.673 14 2 13.327 2 12.5C2 11.673 2.673 11 3.5 11C4.327 11 5 11.673 5 12.5Z";

    public const string Merge16 =
        "M11.503 7.50001C11.502 7.5 11.501 7.5 11.5 7.5H9.8798C9.14999 7.5 8.45662 7.18109 7.98166 6.62698L6.47827 4.87302C6.00332 4.31891 5.30994 4 4.58013 4H2.5C2.22386 4 2 4.22386 2 4.5C2 4.77614 2.22386 5 2.5 5H4.58013C5.01802 5 5.43404 5.19134 5.71902 5.52381L7.22241 7.27777C7.46943 7.56596 7.75865 7.80871 8.07701 8C7.75865 8.19129 7.46943 8.43404 7.22241 8.72223L5.71902 10.4762C5.43404 10.8087 5.01802 11 4.58013 11H2.5C2.22386 11 2 11.2239 2 11.5C2 11.7761 2.22386 12 2.5 12H4.58013C5.30994 12 6.00332 11.6811 6.47827 11.127L7.98166 9.37302C8.45662 8.81891 9.14999 8.5 9.8798 8.5L12.4129 8.50001L10.1204 11.1746C9.94067 11.3843 9.96495 11.6999 10.1746 11.8796C10.3843 12.0593 10.6999 12.0351 10.8796 11.8254L13.8796 8.3254C14.0401 8.13816 14.0401 7.86186 13.8796 7.67461L10.8796 4.17461C10.6999 3.96495 10.3843 3.94067 10.1746 4.12038C9.96495 4.30009 9.94067 4.61574 10.1204 4.8254L12.4129 7.50001H11.503Z";

    public const string Record16 =
        "M8 12C10.2091 12 12 10.2091 12 8C12 5.79086 10.2091 4 8 4C5.79086 4 4 5.79086 4 8C4 10.2091 5.79086 12 8 12ZM8 1C4.13401 1 1 4.13401 1 8C1 11.866 4.13401 15 8 15C11.866 15 15 11.866 15 8C15 4.13401 11.866 1 8 1ZM2 8C2 4.68629 4.68629 2 8 2C11.3137 2 14 4.68629 14 8C14 11.3137 11.3137 14 8 14C4.68629 14 2 11.3137 2 8Z";

    public const string GitCommit16 =
        "M10.95 7.5H14.5C14.7761 7.5 15 7.72386 15 8C15 8.27614 14.7761 8.5 14.5 8.5H10.95C10.7184 9.9178 9.4859 11 8 11C6.5141 11 5.2816 9.9178 5.05 8.5H1.5C1.22386 8.5 1 8.27614 1 8C1 7.72386 1.22386 7.5 1.5 7.5H5.05C5.2816 6.0822 6.5141 5 8 5C9.4859 5 10.7184 6.0822 10.95 7.5ZM8 6C6.89543 6 6 6.89543 6 8C6 9.10457 6.89543 10 8 10C9.10457 10 10 9.10457 10 8C10 6.89543 9.10457 6 8 6Z";

    public const string Rss16 =
        "M2 4.5C2 3.119 3.119 2 4.5 2H11.5C12.881 2 14 3.119 14 4.5V11.5C14 12.881 12.881 14 11.5 14H4.5C3.119 14 2 12.881 2 11.5V4.5ZM4.5 3C3.672 3 3 3.672 3 4.5V11.5C3 12.328 3.672 13 4.5 13H11.5C12.328 13 13 12.328 13 11.5V4.5C13 3.672 12.328 3 11.5 3H4.5ZM5.5 11.25C5.914 11.25 6.25 10.914 6.25 10.5C6.25 10.086 5.914 9.75 5.5 9.75C5.086 9.75 4.75 10.086 4.75 10.5C4.75 10.914 5.086 11.25 5.5 11.25ZM9 10.5C9 8.57 7.43 7 5.5 7C5.224 7 5 7.224 5 7.5C5 7.776 5.224 8 5.5 8C6.879 8 8 9.121 8 10.5C8 10.776 8.224 11 8.5 11C8.776 11 9 10.776 9 10.5ZM12 10.5C12 6.916 9.084 4 5.5 4C5.224 4 5 4.224 5 4.5C5 4.776 5.224 5 5.5 5C8.532 5 11 7.468 11 10.5C11 10.776 11.224 11 11.5 11C11.776 11 12 10.776 12 10.5Z";

    public const string MailInbox16 =
        "M4.5 2C3.11929 2 2 3.11929 2 4.5V11.5C2 12.8807 3.11929 14 4.5 14H11.5C12.8807 14 14 12.8807 14 11.5V4.5C14 3.11929 12.8807 2 11.5 2H4.5ZM13 8H10.5L10.4101 8.00806C10.1769 8.05039 10 8.25454 10 8.5C10 8.55217 9.99216 8.66189 9.96774 8.80843C9.92659 9.05536 9.85276 9.30145 9.74029 9.52639C9.43156 10.1439 8.89734 10.5 8 10.5C7.10266 10.5 6.56844 10.1439 6.25971 9.52639C6.14724 9.30145 6.07341 9.05536 6.03226 8.80843C6.00784 8.66189 6 8.55217 6 8.5C6 8.22386 5.77614 8 5.5 8H3V4.5C3 3.67157 3.67157 3 4.5 3H11.5C12.3284 3 13 3.67157 13 4.5V8ZM3 9H5.044L5.0794 9.17401C5.1363 9.42568 5.22762 9.69828 5.36529 9.97361C5.83781 10.9186 6.70984 11.5 8 11.5C9.29016 11.5 10.1622 10.9186 10.6347 9.97361L10.7295 9.76791C10.8159 9.56329 10.8779 9.36276 10.9206 9.17401L10.955 9H13V11.5C13 12.3284 12.3284 13 11.5 13H4.5C3.67157 13 3 12.3284 3 11.5V9Z";

    public const string MailUnread16 =
        "M14 5.23244C14.5978 4.88663 15 4.24028 15 3.5C15 2.39543 14.1046 1.5 13 1.5C12.0681 1.5 11.285 2.13739 11.063 3C11.0219 3.15976 11 3.32741 11 3.5C11 3.67265 11.0219 3.84019 11.063 4C11.285 4.86262 12.0681 5.5 13 5.5C13.3643 5.5 13.7058 5.40261 14 5.23244ZM4 3H10.0415C10.0142 3.1626 10 3.32964 10 3.5C10 3.67036 10.0142 3.8374 10.0415 4H4C3.44772 4 3 4.44772 3 5V5.73976L8.0001 8.43212L11.9436 6.30871C12.2722 6.43236 12.6282 6.5 13 6.5C13.3506 6.5 13.6872 6.43985 14 6.32929V11C14 12.1046 13.1046 13 12 13H4C2.89543 13 2 12.1046 2 11V5C2 3.89543 2.89543 3 4 3ZM3 6.87552V11C3 11.5523 3.44772 12 4 12H12C12.5523 12 13 11.5523 13 11V6.87562L8.23715 9.44024C8.08916 9.51992 7.91104 9.51992 7.76305 9.44024L3 6.87552Z";

    public const string Archive16 =
        "M6.5 8C6.22386 8 6 8.22386 6 8.5C6 8.77614 6.22386 9 6.5 9H9.5C9.77614 9 10 8.77614 10 8.5C10 8.22386 9.77614 8 9.5 8H6.5ZM1 3.5C1 2.67157 1.67157 2 2.5 2H13.5C14.3284 2 15 2.67157 15 3.5V4.5C15 5.15311 14.5826 5.70873 14 5.91465V11.5C14 12.8807 12.8807 14 11.5 14H4.5C3.11929 14 2 12.8807 2 11.5V5.91465C1.4174 5.70873 1 5.15311 1 4.5V3.5ZM2.5 3C2.22386 3 2 3.22386 2 3.5V4.5C2 4.77614 2.22386 5 2.5 5H13.5C13.7761 5 14 4.77614 14 4.5V3.5C14 3.22386 13.7761 3 13.5 3H2.5ZM3 6V11.5C3 12.3284 3.67157 13 4.5 13H11.5C12.3284 13 13 12.3284 13 11.5V6H3Z";

    public const string AlertOff16 =
        "M11.2929 12L14.1464 14.8536C14.3417 15.0488 14.6583 15.0488 14.8536 14.8536C15.0488 14.6583 15.0488 14.3417 14.8536 14.1464L1.85355 1.14645C1.65829 0.951184 1.34171 0.951184 1.14645 1.14645C0.951184 1.34171 0.951184 1.65829 1.14645 1.85355L3.91116 4.61827C3.64722 5.19081 3.50001 5.82823 3.50001 6.50005V8.90144L2.5357 11.3145C2.47415 11.4685 2.49299 11.6431 2.58601 11.7804C2.67904 11.9178 2.83412 12 3 12H6C6 13.1084 6.89164 14 8 14C9.10835 14 10 13.1084 10 12H11.2929ZM10.2929 11H3.73826L4.46431 9.18319C4.48789 9.12418 4.50001 9.0612 4.50001 8.99765V6.50005C4.50001 6.11116 4.56343 5.73709 4.6805 5.38761L10.2929 11ZM8 13C7.44393 13 7 12.5561 7 12H9C9 12.5561 8.55607 13 8 13ZM11.6896 9.56832L11.5357 9.18319C11.5121 9.12418 11.5 9.0612 11.5 8.99765V6.50005C11.5 4.56705 9.933 3.00005 8.00001 3.00005C7.19186 3.00005 6.44769 3.27394 5.85526 3.73397L5.1438 3.02251C5.92076 2.38363 6.91559 2.00005 8.00001 2.00005C10.4853 2.00005 12.5 4.01476 12.5 6.50005V8.90144L13.4643 11.3145C13.4701 11.3289 13.4751 11.3435 13.4795 11.3582L11.6896 9.56832Z";

    // 15 Distinct 16x16 Fluent-Weight Provider PathIcon Geometries (v3)
    public const string ProviderGitHub16 =
        "M8 1.25C4.27 1.25 1.25 4.27 1.25 8C1.25 10.98 3.18 13.51 5.87 14.41C6.21 14.47 6.33 14.26 6.33 14.08C6.33 13.92 6.32 13.48 6.32 12.91C4.44 13.32 4.05 12.01 4.05 12.01C3.74 11.23 3.3 11.02 3.3 11.02C2.69 10.6 3.35 10.61 3.35 10.61C4.03 10.66 4.38 11.31 4.38 11.31C4.98 12.34 5.96 12.04 6.35 11.87C6.41 11.43 6.59 11.13 6.78 10.96C5.28 10.79 3.7 10.21 3.7 7.62C3.7 6.88 3.96 6.28 4.4 5.8C4.33 5.63 4.1 4.94 4.46 4.01C4.46 4.01 5.03 3.83 6.32 4.7C6.86 4.55 7.43 4.48 8 4.48C8.57 4.48 9.14 4.55 9.68 4.7C10.97 3.83 11.54 4.01 11.54 4.01C11.9 4.94 11.67 5.63 11.6 5.8C12.04 6.28 12.3 6.88 12.3 7.62C12.3 10.22 10.72 10.79 9.21 10.95C9.45 11.16 9.67 11.57 9.67 12.2C9.67 13.1 9.66 13.83 9.66 14.08C9.66 14.26 9.78 14.48 10.13 14.41C12.82 13.51 14.75 10.98 14.75 8C14.75 4.27 11.73 1.25 8 1.25Z";

    public const string ProviderGitLab16 =
        "M4.15 1.7C4.41 1.7 4.64 1.86 4.72 2.1L6 6H10L11.28 2.1C11.36 1.86 11.59 1.7 11.85 1.7C12.11 1.7 12.34 1.86 12.42 2.11L14.55 9.05C14.68 9.45 14.54 9.89 14.2 10.14L8.35 14.38C8.14 14.53 7.86 14.53 7.65 14.38L1.8 10.14C1.46 9.89 1.32 9.45 1.45 9.05L3.58 2.11C3.66 1.86 3.89 1.7 4.15 1.7ZM6 7L8 12.3L10 7H6ZM4.1 3.6L2.55 9.2L6.4 12L4.95 7L4.1 3.6ZM11.05 7L9.6 12L13.45 9.2L11.9 3.6L11.05 7Z";

    public const string ProviderGitea16 =
        "M2.5 4H11.5C13.16 4 14.5 5.34 14.5 7V8C14.5 9.66 13.16 11 11.5 11H10.95C10.71 12.69 9.26 14 7.5 14H5.5C3.57 14 2 12.43 2 10.5V4.5C2 4.22 2.22 4 2.5 4ZM11 10H11.5C12.6 10 13.5 9.1 13.5 8V7C13.5 5.9 12.6 5 11.5 5H11V10ZM3 5V10.5C3 11.88 4.12 13 5.5 13H7.5C8.88 13 10 11.88 10 10.5V5H7V7.6C7.58 7.81 8 8.36 8 9C8 9.83 7.33 10.5 6.5 10.5C5.67 10.5 5 9.83 5 9C5 8.36 5.42 7.81 6 7.6V5H3ZM6.5 8.5C6.22 8.5 6 8.72 6 9C6 9.28 6.22 9.5 6.5 9.5C6.78 9.5 7 9.28 7 9C7 8.72 6.78 8.5 6.5 8.5Z";

    public const string ProviderBitbucket16 =
        "M2.5 2.5H13.5C14.12 2.5 14.59 3.06 14.48 3.67L12.78 12.67C12.69 13.15 12.27 13.5 11.79 13.5H4.21C3.73 13.5 3.31 13.15 3.22 12.67L1.52 3.67C1.41 3.06 1.88 2.5 2.5 2.5ZM2.5 3.5L4.21 12.5H11.79L13.5 3.5H2.5ZM5.75 6H10.25C10.56 6 10.79 6.28 10.74 6.59L10.17 9.59C10.13 9.83 9.92 10 9.68 10H6.32C6.08 10 5.87 9.83 5.83 9.59L5.26 6.59C5.21 6.28 5.44 6 5.75 6ZM6.35 7L6.73 9H9.27L9.65 7H6.35Z";

    public const string ProviderBitbucketDc16 =
        "M3 1.5H13C13.6 1.5 14.05 2.04 13.96 2.63L12.96 8.17C12.88 8.65 12.46 9 11.98 9H4.02C3.54 9 3.12 8.65 3.04 8.17L2.04 2.63C1.95 2.04 2.4 1.5 3 1.5ZM3.02 2.5L4.02 8H11.98L12.98 2.5H3.02ZM3 10.5H13C13.55 10.5 14 10.95 14 11.5V13.5C14 14.05 13.55 14.5 13 14.5H3C2.45 14.5 2 14.05 2 13.5V11.5C2 10.95 2.45 10.5 3 10.5ZM3 11.5V13.5H13V11.5H3ZM4.75 11.95C5.05 11.95 5.3 12.2 5.3 12.5C5.3 12.8 5.05 13.05 4.75 13.05C4.45 13.05 4.2 12.8 4.2 12.5C4.2 12.2 4.45 11.95 4.75 11.95ZM7.25 11.95C7.55 11.95 7.8 12.2 7.8 12.5C7.8 12.8 7.55 13.05 7.25 13.05C6.95 13.05 6.7 12.8 6.7 12.5C6.7 12.2 6.95 11.95 7.25 11.95Z";

    public const string ProviderGitee16 =
        "M8 1.25C4.27 1.25 1.25 4.27 1.25 8C1.25 11.73 4.27 14.75 8 14.75C11.73 14.75 14.75 11.73 14.75 8C14.75 4.27 11.73 1.25 8 1.25ZM8 2.25C11.18 2.25 13.75 4.82 13.75 8C13.75 11.18 11.18 13.75 8 13.75C4.82 13.75 2.25 11.18 2.25 8C2.25 4.82 4.82 2.25 8 2.25ZM6.5 4.75H11C11.28 4.75 11.5 4.97 11.5 5.25C11.5 5.53 11.28 5.75 11 5.75H6.5C6.09 5.75 5.75 6.09 5.75 6.5V9.5C5.75 9.91 6.09 10.25 6.5 10.25H9.5C9.91 10.25 10.25 9.91 10.25 9.5V8.5H8C7.72 8.5 7.5 8.28 7.5 8C7.5 7.72 7.72 7.5 8 7.5H10.75C11.03 7.5 11.25 7.72 11.25 8V9.5C11.25 10.47 10.47 11.25 9.5 11.25H6.5C5.53 11.25 4.75 10.47 4.75 9.5V6.5C4.75 5.53 5.53 4.75 6.5 4.75Z";

    public const string ProviderGitCode16 =
        "M5.35 4.15C5.55 4.34 5.55 4.66 5.35 4.85L2.21 8L5.35 11.15C5.55 11.34 5.55 11.66 5.35 11.85C5.16 12.05 4.84 12.05 4.65 11.85L1.15 8.35C0.95 8.16 0.95 7.84 1.15 7.65L4.65 4.15C4.84 3.95 5.16 3.95 5.35 4.15ZM10.65 4.15C10.84 3.95 11.16 3.95 11.35 4.15L14.85 7.65C15.05 7.84 15.05 8.16 14.85 8.35L11.35 11.85C11.16 12.05 10.84 12.05 10.65 11.85C10.45 11.66 10.45 11.34 10.65 11.15L13.79 8L10.65 4.85C10.45 4.66 10.45 4.34 10.65 4.15ZM8 5C8.14 5 8.27 5.06 8.36 5.16L10.61 7.66C10.78 7.85 10.78 8.15 10.61 8.34L8.36 10.84C8.17 11.05 7.83 11.05 7.64 10.84L5.39 8.34C5.22 8.15 5.22 7.85 5.39 7.66L7.64 5.16C7.73 5.06 7.86 5 8 5ZM8 6.26L6.43 8L8 9.74L9.57 8L8 6.26Z";

    public const string ProviderHuggingFace16 =
        "M8 1.5C5.07 1.5 2.7 3.87 2.7 6.8C2.7 9.73 5.07 12.1 8 12.1C10.93 12.1 13.3 9.73 13.3 6.8C13.3 3.87 10.93 1.5 8 1.5ZM8 2.5C10.37 2.5 12.3 4.43 12.3 6.8C12.3 9.17 10.37 11.1 8 11.1C5.63 11.1 3.7 9.17 3.7 6.8C3.7 4.43 5.63 2.5 8 2.5ZM6.25 5.15C6.66 5.15 7 5.49 7 5.9C7 6.31 6.66 6.65 6.25 6.65C5.84 6.65 5.5 6.31 5.5 5.9C5.5 5.49 5.84 5.15 6.25 5.15ZM9.75 5.15C10.16 5.15 10.5 5.49 10.5 5.9C10.5 6.31 10.16 6.65 9.75 6.65C9.34 6.65 9 6.31 9 5.9C9 5.49 9.34 5.15 9.75 5.15ZM5.75 7.9C5.98 7.77 6.27 7.85 6.4 8.08C6.72 8.63 7.31 9 8 9C8.69 9 9.28 8.63 9.6 8.08C9.73 7.85 10.02 7.77 10.25 7.9C10.48 8.03 10.56 8.32 10.43 8.55C9.95 9.39 9.04 9.95 8 9.95C6.96 9.95 6.05 9.39 5.57 8.55C5.44 8.32 5.52 8.03 5.75 7.9ZM2.5 11.8C2.78 11.8 3 12.02 3 12.3C3 12.96 3.54 13.5 4.2 13.5H5.5C5.78 13.5 6 13.72 6 14C6 14.28 5.78 14.5 5.5 14.5H4.2C2.98 14.5 2 13.52 2 12.3C2 12.02 2.22 11.8 2.5 11.8ZM13.5 11.8C13.78 11.8 14 12.02 14 12.3C14 13.52 13.02 14.5 11.8 14.5H10.5C10.22 14.5 10 14.28 10 14C10 13.72 10.22 13.5 10.5 13.5H11.8C12.46 13.5 13 12.96 13 12.3C13 12.02 13.22 11.8 13.5 11.8Z";

    public const string ProviderGerrit16 =
        "M3 2.5H13C13.83 2.5 14.5 3.17 14.5 4V12C14.5 12.83 13.83 13.5 13 13.5H3C2.17 13.5 1.5 12.83 1.5 12V4C1.5 3.17 2.17 2.5 3 2.5ZM3 3.5C2.72 3.5 2.5 3.72 2.5 4V12C2.5 12.28 2.72 12.5 3 12.5H7.5V3.5H3ZM8.5 12.5H13C13.28 12.5 13.5 12.28 13.5 12V4C13.5 3.72 13.28 3.5 13 3.5H8.5V12.5ZM3.75 7.5H6.25C6.53 7.5 6.75 7.72 6.75 8C6.75 8.28 6.53 8.5 6.25 8.5H3.75C3.47 8.5 3.25 8.28 3.25 8C3.25 7.72 3.47 7.5 3.75 7.5ZM11 6.25C11.28 6.25 11.5 6.47 11.5 6.75V7.5H12.25C12.53 7.5 12.75 7.72 12.75 8C12.75 8.28 12.53 8.5 12.25 8.5H11.5V9.25C11.5 9.53 11.28 9.75 11 9.75C10.72 9.75 10.5 9.53 10.5 9.25V8.5H9.75C9.47 8.5 9.25 8.28 9.25 8C9.25 7.72 9.47 7.5 9.75 7.5H10.5V6.75C10.5 6.47 10.72 6.25 11 6.25Z";

    public const string ProviderLinear16 =
        "M8 1.5C4.41 1.5 1.5 4.41 1.5 8C1.5 11.59 4.41 14.5 8 14.5C11.59 14.5 14.5 11.59 14.5 8C14.5 4.41 11.59 1.5 8 1.5ZM8 2.5C11.04 2.5 13.5 4.96 13.5 8C13.5 9.15 13.15 10.22 12.54 11.11L4.89 3.46C5.78 2.85 6.85 2.5 8 2.5ZM3.9 4.44L11.56 12.1C11.2 12.42 10.8 12.69 10.37 12.92L3.08 5.63C3.31 5.2 3.58 4.8 3.9 4.44ZM2.65 6.72L9.28 13.35C8.87 13.45 8.44 13.5 8 13.5C7.82 13.5 7.64 13.49 7.46 13.47L2.53 8.54C2.51 8.36 2.5 8.18 2.5 8C2.5 7.56 2.55 7.13 2.65 6.72Z";

    public const string ProviderDiscourse16 =
        "M8 1.5C11.59 1.5 14.5 4.41 14.5 8C14.5 11.59 11.59 14.5 8 14.5H2C1.72 14.5 1.5 14.28 1.5 14V8C1.5 4.41 4.41 1.5 8 1.5ZM8 2.5C4.96 2.5 2.5 4.96 2.5 8V13.5H8C11.04 13.5 13.5 11.04 13.5 8C13.5 4.96 11.04 2.5 8 2.5ZM5.5 6H10.5C10.78 6 11 6.22 11 6.5C11 6.78 10.78 7 10.5 7H5.5C5.22 7 5 6.78 5 6.5C5 6.22 5.22 6 5.5 6ZM5.5 9H8.75C9.03 9 9.25 9.22 9.25 9.5C9.25 9.78 9.03 10 8.75 10H5.5C5.22 10 5 9.78 5 9.5C5 9.22 5.22 9 5.5 9Z";

    public const string ProviderSentry16 =
        "M8.45 2.25L14.4 12.25C14.62 12.62 14.36 13.1 13.92 13.1H11.1C10.82 13.1 10.6 12.88 10.6 12.6C10.6 9.85 8.85 7.45 6.3 6.35L5.72 7.35C5.58 7.59 5.27 7.67 5.03 7.53C4.79 7.39 4.71 7.08 4.85 6.84L7.55 2.25C7.75 1.91 8.25 1.91 8.45 2.25ZM8 3.45L6.82 5.46C9.64 6.66 11.52 9.26 11.6 12.1H13.15L8 3.45ZM3.72 8.75C3.92 8.42 4.37 8.41 4.6 8.7C6.85 9.25 8.55 10.95 8.85 12.6C8.9 12.88 8.68 13.1 8.4 13.1H2.08C1.64 13.1 1.38 12.62 1.6 12.25L3.72 8.75ZM4.12 10.02L2.88 12.1H7.7C7.22 10.92 5.82 10.16 4.12 10.02Z";

    public const string ProviderGotify16 =
        "M6.5 3C4.57 3 3 4.57 3 6.5V9.1L2.08 11.15C1.93 11.49 2.18 11.88 2.55 11.88H4.55C4.76 12.81 5.55 13.5 6.5 13.5C7.45 13.5 8.24 12.81 8.45 11.88H10.45C10.82 11.88 11.07 11.49 10.92 11.15L10 9.1V6.5C10 4.57 8.43 3 6.5 3ZM6.5 4C7.88 4 9 5.12 9 6.5V9.3L9.71 10.88H3.29L4 9.3V6.5C4 5.12 5.12 4 6.5 4ZM5.58 11.88H7.42C7.24 12.25 6.9 12.5 6.5 12.5C6.1 12.5 5.76 12.25 5.58 11.88ZM10.85 3.15C11.05 2.95 11.36 2.95 11.56 3.15C12.25 3.84 12.64 4.78 12.64 5.75C12.64 6.03 12.42 6.25 12.14 6.25C11.86 6.25 11.64 6.03 11.64 5.75C11.64 5.04 11.36 4.36 10.85 3.85C10.66 3.66 10.66 3.34 10.85 3.15ZM12.25 1.65C12.45 1.45 12.76 1.45 12.96 1.65C14.12 2.81 14.75 4.35 14.75 5.95C14.75 6.23 14.53 6.45 14.25 6.45C13.97 6.45 13.75 6.23 13.75 5.95C13.75 4.61 13.22 3.33 12.25 2.35C12.06 2.16 12.06 1.84 12.25 1.65Z";

    public const string ProviderNtfy16 =
        "M3.5 2H12.5C13.6 2 14.5 2.9 14.5 4V9.5C14.5 10.6 13.6 11.5 12.5 11.5H6.15L3.32 13.88C2.99 14.16 2.5 13.92 2.5 13.5V11.35C1.9 11.02 1.5 10.31 1.5 9.5V4C1.5 2.9 2.4 2 3.5 2ZM3.5 3C2.95 3 2.5 3.45 2.5 4V9.5C2.5 10.05 2.95 10.5 3.5 10.5V12.42L5.79 10.5H12.5C13.05 10.5 13.5 10.05 13.5 9.5V4C13.5 3.45 13.05 3 12.5 3H3.5ZM4.35 4.85C4.55 4.66 4.86 4.66 5.06 4.85L6.86 6.4C7.08 6.59 7.08 6.91 6.86 7.1L5.06 8.65C4.85 8.83 4.53 8.81 4.35 8.6C4.17 8.39 4.19 8.07 4.4 7.89L5.73 6.75L4.4 5.61C4.19 5.43 4.17 5.11 4.35 4.85ZM8 7.75H11.25C11.53 7.75 11.75 7.97 11.75 8.25C11.75 8.53 11.53 8.75 11.25 8.75H8C7.72 8.75 7.5 8.53 7.5 8.25C7.5 7.97 7.72 7.75 8 7.75Z";

    public const string ProviderFeed16 = Rss16;

    // Verified Segoe Fluent Icons codepoints
    public const string GlyphRead = "\uE8C3";
    public const string GlyphHide = "\uED1A";
    public const string GlyphDelete = "\uE74D";
    public const string GlyphResolve = "\uE930";
    public const string GlyphRingerSilent = "\uE7ED";
    public const string GlyphRinger = "\uEA8F";
    public const string GlyphOpenExternal = "\uE8A7";
    public const string GlyphCopy = "\uE8C8";
    public const string GlyphWarning = "\uE7BA";
    public const string GlyphBug = "\uEBE8";
    public const string GlyphComment = "\uE90A";
    public const string GlyphPackage = "\uE7B8";
    public const string GlyphDiagnostic = "\uE9D9";
    public const string GlyphCheckboxComposite = "\uE73A";
    public const string GlyphFolder = "\uE8B7";
    public const string GlyphCode = "\uE943";
    public const string GlyphPeople = "\uE716";
    public const string GlyphContact = "\uE77B";
    public const string GlyphMail = "\uE715";
    public const string GlyphClock = "\uE917";
    public const string GlyphStatusCheck = "\uE930";
    public const string GlyphCheckMark = "\uE73E";
    public const string GlyphStatusError = "\uEA39";
    public const string GlyphStatusExclamation = "\uF13C";
    public const string GlyphStatusSync = "\uE895";
    public const string GlyphGroupList = "\uF168";
    public const string GlyphSort = "\uE8CB";

    public static Geometry CreateGeometry(string pathData)
    {
        return (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), pathData);
    }

    public static PathIcon CreatePathIcon(string pathData)
    {
        return new PathIcon
        {
            Data = CreateGeometry(pathData),
            Width = 16,
            Height = 16,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
    }

    public static IconSource CreateIconSource(string? pathData, string fallbackGlyph)
    {
        if (!string.IsNullOrEmpty(pathData))
        {
            return new PathIconSource { Data = CreateGeometry(pathData) };
        }
        return new FontIconSource { Glyph = fallbackGlyph };
    }

    public static IconElement CreateIconElement(string? pathData, string fallbackGlyph, double fontSize = 14)
    {
        if (!string.IsNullOrEmpty(pathData))
        {
            return CreatePathIcon(pathData);
        }
        return new FontIcon
        {
            Glyph = fallbackGlyph,
            FontSize = fontSize,
        };
    }

    public static string ResolveProviderPathData(string forgeId, string category = "")
    {
        string forge = (forgeId ?? string.Empty).ToLowerInvariant();
        string cat = (category ?? string.Empty).ToLowerInvariant();

        return forge switch
        {
            "github" => ProviderGitHub16,
            "gitlab" => ProviderGitLab16,
            "gitea" or "forgejo" => ProviderGitea16,
            "bitbucket" => ProviderBitbucket16,
            "bitbucket_dc" or "bitbucket_data_center" => ProviderBitbucketDc16,
            "gitee" => ProviderGitee16,
            "gitcode" => ProviderGitCode16,
            "huggingface" => ProviderHuggingFace16,
            "gerrit" => ProviderGerrit16,
            "linear" => ProviderLinear16,
            "discourse" => ProviderDiscourse16,
            "sentry" => ProviderSentry16,
            "gotify" => ProviderGotify16,
            "ntfy" => ProviderNtfy16,
            "feed" => ProviderFeed16,
            _ => cat switch
            {
                "feed" => ProviderFeed16,
                "observability" => ProviderSentry16,
                "push_relay" => ProviderGotify16,
                "issue_tracker" => ProviderLinear16,
                "community" => ProviderDiscourse16,
                "code_review" => ProviderGerrit16,
                _ => BranchRequest16,
            },
        };
    }

    public static IconElement CreateProviderIconElement(string forgeId, string category)
    {
        return CreatePathIcon(ResolveProviderPathData(forgeId, category));
    }

    /// <summary>
    /// Tasteful Fluent brand-family tints used strictly inside AddAccountDialog Step 1/2 icon badges.
    /// </summary>
    public static (SolidColorBrush Foreground, SolidColorBrush Background) ResolveProviderTint(
        string forgeId,
        string category,
        bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorHighlightColor", Color.FromArgb(255, 0x1A, 0xEB, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        string forge = (forgeId ?? string.Empty).ToLowerInvariant();
        string cat = (category ?? string.Empty).ToLowerInvariant();

        return forge switch
        {
            "github" => isDark
                ? (new SolidColorBrush(Color.FromArgb(255, 0xF0, 0xF6, 0xFC)), new SolidColorBrush(Color.FromArgb(0x1A, 0xFF, 0xFF, 0xFF)))
                : (new SolidColorBrush(Color.FromArgb(255, 0x24, 0x29, 0x2F)), new SolidColorBrush(Color.FromArgb(0x14, 0x00, 0x00, 0x00))),
            "gitlab" => isDark
                ? (new SolidColorBrush(Color.FromArgb(255, 0xFF, 0xA0, 0x7A)), new SolidColorBrush(Color.FromArgb(0x2C, 0xE2, 0x43, 0x29)))
                : (new SolidColorBrush(Color.FromArgb(255, 0xC4, 0x4D, 0x12)), new SolidColorBrush(Color.FromArgb(0x1C, 0xE2, 0x43, 0x29))),
            "gitea" or "forgejo" => SemanticSuccess(isDark),
            "bitbucket" or "bitbucket_dc" or "bitbucket_data_center" => SemanticAttention(isDark),
            "gitee" => SemanticCritical(isDark),
            "gitcode" or "ntfy" => isDark
                ? (new SolidColorBrush(Color.FromArgb(255, 0x5C, 0xD6, 0xDF)), new SolidColorBrush(Color.FromArgb(0x26, 0x5C, 0xD6, 0xDF)))
                : (new SolidColorBrush(Color.FromArgb(255, 0x0E, 0x6F, 0x78)), new SolidColorBrush(Color.FromArgb(0x18, 0x0E, 0x6F, 0x78))),
            "huggingface" => SemanticCaution(isDark),
            "gerrit" => isDark
                ? (new SolidColorBrush(Color.FromArgb(255, 0xA4, 0xB0, 0xFF)), new SolidColorBrush(Color.FromArgb(0x28, 0x4B, 0x56, 0xB2)))
                : (new SolidColorBrush(Color.FromArgb(255, 0x4B, 0x56, 0xB2)), new SolidColorBrush(Color.FromArgb(0x18, 0x4B, 0x56, 0xB2))),
            "linear" => SemanticMerged(isDark),
            "discourse" => SemanticSuccess(isDark),
            "sentry" => SemanticCritical(isDark),
            "gotify" => SemanticAttention(isDark),
            "feed" => SemanticCaution(isDark),
            _ => cat switch
            {
                "observability" => SemanticCritical(isDark),
                "push_relay" => SemanticAttention(isDark),
                "feed" => SemanticCaution(isDark),
                "issue_tracker" => SemanticMerged(isDark),
                "community" => SemanticSuccess(isDark),
                _ => SemanticNeutral(isDark),
            },
        };
    }

    public static (string? PathData, string Glyph, SolidColorBrush Foreground, SolidColorBrush Background) ResolveSubjectVisual(
        string subjectType,
        string? state,
        string sourceCategory,
        bool isDark)
    {
        string st = (subjectType ?? string.Empty).ToLowerInvariant();
        string s = (state ?? string.Empty).ToLowerInvariant();
        string cat = (sourceCategory ?? string.Empty).ToLowerInvariant();

        if (st is "pullrequest" or "pull_request" or "mergerequest" or "merge_request")
        {
            if (s == "merged")
            {
                var (fg, bg) = SemanticMerged(isDark);
                return (Merge16, string.Empty, fg, bg);
            }
            if (s is "closed" or "draft")
            {
                var (fg, bg) = SemanticNeutral(isDark);
                return (BranchRequest16, string.Empty, fg, bg);
            }
            var (okFg, okBg) = SemanticSuccess(isDark);
            return (BranchRequest16, string.Empty, okFg, okBg);
        }

        if (st == "issue")
        {
            var (fg, bg) = s switch
            {
                "closed" or "completed" or "resolved" => SemanticMerged(isDark),
                "unresolved" or "failure" => SemanticCritical(isDark),
                _ => SemanticSuccess(isDark),
            };
            return (Record16, string.Empty, fg, bg);
        }

        if (st == "commit")
        {
            var (fg, bg) = SemanticNeutral(isDark);
            return (GitCommit16, string.Empty, fg, bg);
        }

        if (st is "feedentry" or "feed_entry" or "article" || cat == "feed")
        {
            var (fg, bg) = SemanticNeutral(isDark);
            return (Rss16, string.Empty, fg, bg);
        }

        if (st is "securityalert" or "security_alert" or "alert" or "incident" || cat == "observability")
        {
            var (fg, bg) = s == "resolved" ? SemanticSuccess(isDark) : SemanticCritical(isDark);
            return (null, cat == "observability" ? GlyphBug : GlyphWarning, fg, bg);
        }

        if (st is "checksuite" or "check_suite" or "workflowrun" or "workflow_run" or "pipeline")
        {
            if (s is "failure" or "failed" or "timed_out" or "action_required" or "cancelled")
            {
                var (fg, bg) = SemanticCritical(isDark);
                return (null, GlyphStatusError, fg, bg);
            }
            if (s is "success" or "passing")
            {
                var (fg, bg) = SemanticSuccess(isDark);
                return (null, GlyphStatusCheck, fg, bg);
            }
            var (fg2, bg2) = SemanticAttention(isDark);
            return (null, GlyphDiagnostic, fg2, bg2);
        }

        if (st is "pushmessage" or "push_message" or "message" || cat == "push_relay")
        {
            var (fg, bg) = SemanticAttention(isDark);
            return (null, GlyphRinger, fg, bg);
        }

        if (st == "release")
        {
            var (fg, bg) = SemanticAttention(isDark);
            return (null, GlyphPackage, fg, bg);
        }

        if (st == "discussion")
        {
            var (fg, bg) = SemanticAttention(isDark);
            return (null, GlyphComment, fg, bg);
        }

        if (cat == "issue_tracker")
        {
            var (fg, bg) = SemanticAttention(isDark);
            return (null, GlyphCheckboxComposite, fg, bg);
        }

        var (defFg, defBg) = SemanticNeutral(isDark);
        return (MailInbox16, string.Empty, defFg, defBg);
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) ResolveStateVisual(string? state, bool isDark)
    {
        return (state ?? string.Empty).ToLowerInvariant() switch
        {
            "open" or "reopened" or "success" or "passing" or "resolved" or "answered" => SemanticSuccess(isDark),
            "merged" or "completed" => SemanticMerged(isDark),
            "failure" or "failed" or "unresolved" or "action_required" or "timed_out" or "cancelled" => SemanticCritical(isDark),
            "in_progress" or "merge_queue" or "pending" or "queued" or "requested" or "waiting" => SemanticAttention(isDark),
            _ => SemanticNeutral(isDark),
        };
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) ResolveUrgencyVisual(string? urgency, bool isDark)
    {
        return (urgency ?? string.Empty).ToLowerInvariant() switch
        {
            "urgent" => SemanticCritical(isDark),
            "high" => SemanticCaution(isDark),
            _ => SemanticNeutral(isDark),
        };
    }

    public static (string Glyph, SolidColorBrush Foreground, SolidColorBrush Background) ResolveReviewerVerdictVisual(
        string? state,
        bool isDark)
    {
        return (state ?? "pending").ToLowerInvariant() switch
        {
            "approved" => (GlyphStatusCheck, SemanticSuccess(isDark).Foreground, SemanticSuccess(isDark).Background),
            "changes_requested" => (GlyphWarning, SemanticCritical(isDark).Foreground, SemanticCritical(isDark).Background),
            "commented" => (GlyphComment, SemanticAttention(isDark).Foreground, SemanticAttention(isDark).Background),
            "dismissed" => (GlyphHide, SemanticNeutral(isDark).Foreground, SemanticNeutral(isDark).Background),
            _ => (GlyphClock, SemanticNeutral(isDark).Foreground, SemanticNeutral(isDark).Background),
        };
    }

    public static (string Glyph, SolidColorBrush Foreground, SolidColorBrush Background) ResolveChecksVisual(
        string? checksStatus,
        uint checksFailed,
        bool isDark)
    {
        return InboxPresentationFormatter.ClassifyCheckStatus(checksStatus, checksFailed) switch
        {
            "failure" => (GlyphStatusError, SemanticCritical(isDark).Foreground, SemanticCritical(isDark).Background),
            "success" => (GlyphStatusCheck, SemanticSuccess(isDark).Foreground, SemanticSuccess(isDark).Background),
            _ => (GlyphStatusSync, SemanticAttention(isDark).Foreground, SemanticAttention(isDark).Background),
        };
    }

    /// <summary>
    /// Cohesive GitHub Dark Dimmed surface palette overrides shared across <see cref="MainWindow"/>,
    /// <see cref="Views.SettingsPage"/>, <see cref="Views.TrayFlyoutWindow"/>, and modal dialogs.
    /// Includes CommunityToolkit <c>SettingsCard</c> / <c>SettingsExpander</c> and WinUI <c>Expander</c> keys.
    /// </summary>
    public static readonly (string Key, Color Color)[] DarkDimmedSurfaceResources =
    [
        ("CardBackgroundFillColorDefaultBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("CardBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x26, 0x2C, 0x34)),
        ("CardStrokeColorDefaultBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("LayerFillColorDefaultBrush", Color.FromArgb(0xD8, 0x22, 0x27, 0x2E)),
        ("DividerStrokeColorDefaultBrush", Color.FromArgb(255, 0x37, 0x3E, 0x47)),
        ("SolidBackgroundFillColorSecondaryBrush", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("SettingsCardBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("SettingsCardBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42)),
        ("SettingsCardBackgroundPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36)),
        ("SettingsCardBackgroundDisabled", Color.FromArgb(255, 0x26, 0x2C, 0x34)),
        ("SettingsCardBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("SettingsCardBorderBrushPointerOver", Color.FromArgb(255, 0x54, 0x5D, 0x68)),
        ("SettingsCardBorderBrushPressed", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("SettingsCardBorderBrushDisabled", Color.FromArgb(255, 0x37, 0x3E, 0x47)),
        ("SettingsExpanderHeaderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("SettingsExpanderContentBackground", Color.FromArgb(255, 0x26, 0x2C, 0x34)),
        ("ExpanderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("ExpanderHeaderBackground", Color.FromArgb(255, 0x2D, 0x33, 0x3B)),
        ("ExpanderHeaderBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42)),
        ("ExpanderHeaderBackgroundPressed", Color.FromArgb(255, 0x28, 0x2E, 0x36)),
        ("ExpanderHeaderBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("ExpanderContentBackground", Color.FromArgb(255, 0x26, 0x2C, 0x34)),
        ("ExpanderContentBorderBrush", Color.FromArgb(255, 0x44, 0x4C, 0x56)),
        ("ListViewItemBackgroundPointerOver", Color.FromArgb(255, 0x32, 0x39, 0x42)),
        ("ListViewItemBackgroundSelected", Color.FromArgb(255, 0x37, 0x3E, 0x47)),
        ("ListViewItemBackgroundSelectedPointerOver", Color.FromArgb(255, 0x3D, 0x45, 0x50)),
        ("ListViewItemBackgroundSelectedPressed", Color.FromArgb(255, 0x32, 0x39, 0x42)),
    ];

    /// <summary>
    /// Returns an opaque theme-matching surface brush for sticky group headers so scrolled rows
    /// never bleed through translucent card fills, or <c>Transparent</c> when sticky headers are off.
    /// </summary>
    public static SolidColorBrush ResolveStickyGroupHeaderBrush(
        bool stickyHeadersEnabled,
        bool isDark,
        bool isDarkDimmed)
    {
        if (!stickyHeadersEnabled)
        {
            return new SolidColorBrush(Color.FromArgb(0, 0, 0, 0));
        }

        if (IsHighContrast())
        {
            return ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00));
        }

        if (isDark)
        {
            return isDarkDimmed
                ? new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B))
                : new SolidColorBrush(Color.FromArgb(255, 0x2B, 0x2B, 0x2B));
        }

        return new SolidColorBrush(Color.FromArgb(255, 0xFC, 0xFC, 0xFC));
    }

    public static bool IsHighContrast()
    {
        try
        {
            return new AccessibilitySettings().HighContrast;
        }
        catch
        {
            return false;
        }
    }

    private static SolidColorBrush ResolveHighContrastBrush(string resourceKey, Color fallbackColor)
    {
        try
        {
            if (Application.Current?.Resources is ResourceDictionary res)
            {
                if (res.TryGetValue(resourceKey, out object? obj))
                {
                    if (obj is SolidColorBrush scb) return scb;
                    if (obj is Color c) return new SolidColorBrush(c);
                }
            }
        }
        catch
        {
            // Fall through to safe fallback brush.
        }
        return new SolidColorBrush(fallbackColor);
    }

    // Verified official Fluent 2 Light / Dark semantic tokens (with High Contrast semantic fallback)
    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticSuccess(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorHighlightColor", Color.FromArgb(255, 0x1A, 0xEB, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(255, 0x6C, 0xCB, 0x5F)), new SolidColorBrush(Color.FromArgb(255, 0x39, 0x3D, 0x1B)))
            : (new SolidColorBrush(Color.FromArgb(255, 0x0F, 0x7B, 0x0F)), new SolidColorBrush(Color.FromArgb(255, 0xDF, 0xF6, 0xDD)));
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticCaution(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorWindowTextColor", Color.FromArgb(255, 0xFF, 0xFF, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(255, 0xFC, 0xE1, 0x00)), new SolidColorBrush(Color.FromArgb(255, 0x43, 0x35, 0x19)))
            : (new SolidColorBrush(Color.FromArgb(255, 0x9D, 0x5D, 0x00)), new SolidColorBrush(Color.FromArgb(255, 0xFF, 0xF4, 0xCE)));
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticCritical(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorHighlightColor", Color.FromArgb(255, 0x1A, 0xEB, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(255, 0xFF, 0x99, 0xA4)), new SolidColorBrush(Color.FromArgb(255, 0x44, 0x27, 0x26)))
            : (new SolidColorBrush(Color.FromArgb(255, 0xC4, 0x2B, 0x1C)), new SolidColorBrush(Color.FromArgb(255, 0xFD, 0xE7, 0xE9)));
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticAttention(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorHighlightColor", Color.FromArgb(255, 0x1A, 0xEB, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(255, 0x60, 0xCD, 0xFF)), new SolidColorBrush(Color.FromArgb(0x28, 0x60, 0xCD, 0xFF)))
            : (new SolidColorBrush(Color.FromArgb(255, 0x00, 0x5F, 0xB8)), new SolidColorBrush(Color.FromArgb(0x18, 0x00, 0x5F, 0xB8)));
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticMerged(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorHighlightColor", Color.FromArgb(255, 0x1A, 0xEB, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(255, 0xC2, 0x97, 0xFF)), new SolidColorBrush(Color.FromArgb(0x2E, 0x89, 0x57, 0xE5)))
            : (new SolidColorBrush(Color.FromArgb(255, 0x82, 0x50, 0xDF)), new SolidColorBrush(Color.FromArgb(0x1F, 0x82, 0x50, 0xDF)));
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticNeutral(bool isDark)
    {
        if (IsHighContrast())
        {
            return (
                ResolveHighContrastBrush("SystemColorWindowTextColor", Color.FromArgb(255, 0xFF, 0xFF, 0xFF)),
                ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00)));
        }

        return isDark
            ? (new SolidColorBrush(Color.FromArgb(0xC5, 0xFF, 0xFF, 0xFF)), new SolidColorBrush(Color.FromArgb(0x14, 0xFF, 0xFF, 0xFF)))
            : (new SolidColorBrush(Color.FromArgb(0x9E, 0x00, 0x00, 0x00)), new SolidColorBrush(Color.FromArgb(0x0A, 0x00, 0x00, 0x00)));
    }

    /// <summary>
    /// Computes perceptual WCAG 2.1 contrast-safe (&gt;= 5.0:1) Fluent 2 label brushes against the
    /// composited pill background (<c>#2B2B2B</c> Dark / <c>#FFFFFF</c> Light) for arbitrary hex colors.
    /// </summary>
    public static (SolidColorBrush Foreground, SolidColorBrush Background, SolidColorBrush Border) ComputeAccessibleLabelColors(
        string? hex,
        bool isDark)
    {
        if (IsHighContrast())
        {
            SolidColorBrush hcFg = ResolveHighContrastBrush("SystemColorWindowTextColor", Color.FromArgb(255, 0xFF, 0xFF, 0xFF));
            SolidColorBrush hcBg = ResolveHighContrastBrush("SystemColorWindowColor", Color.FromArgb(255, 0x00, 0x00, 0x00));
            return (hcFg, hcBg, hcFg);
        }

        Color baseColor = ParseHexColor(hex);
        RgbToHsl(baseColor.R, baseColor.G, baseColor.B, out double h, out double s, out double l);

        byte fillAlpha = isDark ? (byte)0x38 : (byte)0x24;
        byte borderAlpha = isDark ? (byte)0x55 : (byte)0x45;

        double alpha = fillAlpha / 255.0;
        byte sheetChannel = isDark ? (byte)0x2B : (byte)0xFF;
        byte compBgR = (byte)Math.Clamp((int)Math.Round(baseColor.R * alpha + sheetChannel * (1.0 - alpha)), 0, 255);
        byte compBgG = (byte)Math.Clamp((int)Math.Round(baseColor.G * alpha + sheetChannel * (1.0 - alpha)), 0, 255);
        byte compBgB = (byte)Math.Clamp((int)Math.Round(baseColor.B * alpha + sheetChannel * (1.0 - alpha)), 0, 255);
        double bgLum = RelativeLuminance(compBgR, compBgG, compBgB);

        double targetL = isDark ? Math.Max(0.72, Math.Min(0.86, l)) : Math.Min(0.36, Math.Max(0.20, l));
        double targetS = isDark ? Math.Min(0.85, Math.Max(s, 0.45)) : Math.Min(0.85, Math.Max(s, 0.40));
        HslToRgb(h, targetS, targetL, out byte fgR, out byte fgG, out byte fgB);

        const double minContrast = 5.0;
        for (int step = 0; step < 30; step++)
        {
            double fgLum = RelativeLuminance(fgR, fgG, fgB);
            if (ContrastRatio(fgLum, bgLum) >= minContrast)
            {
                break;
            }

            if (isDark)
            {
                targetL = Math.Min(0.98, targetL + 0.02);
                if (targetL > 0.88)
                {
                    targetS = Math.Max(0.20, targetS - 0.04);
                }
            }
            else
            {
                targetL = Math.Max(0.06, targetL - 0.02);
            }

            HslToRgb(h, targetS, targetL, out fgR, out fgG, out fgB);
        }

        return (
            new SolidColorBrush(Color.FromArgb(255, fgR, fgG, fgB)),
            new SolidColorBrush(Color.FromArgb(fillAlpha, baseColor.R, baseColor.G, baseColor.B)),
            new SolidColorBrush(Color.FromArgb(borderAlpha, baseColor.R, baseColor.G, baseColor.B))
        );
    }

    private static double RelativeLuminance(byte rByte, byte gByte, byte bByte)
    {
        static double Linearize(byte c)
        {
            double srgb = c / 255.0;
            return srgb <= 0.03928 ? srgb / 12.92 : Math.Pow((srgb + 0.055) / 1.055, 2.4);
        }

        return 0.2126 * Linearize(rByte) + 0.7152 * Linearize(gByte) + 0.0722 * Linearize(bByte);
    }

    private static double ContrastRatio(double lum1, double lum2)
    {
        double lighter = Math.Max(lum1, lum2);
        double darker = Math.Min(lum1, lum2);
        return (lighter + 0.05) / (darker + 0.05);
    }

    public static Color ParseHexColor(string? hex)
    {
        string clean = (hex ?? string.Empty).Trim().TrimStart('#');
        if (clean.Length == 6 &&
            byte.TryParse(clean[..2], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte r) &&
            byte.TryParse(clean[2..4], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte g) &&
            byte.TryParse(clean[4..6], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out byte b))
        {
            return Color.FromArgb(255, r, g, b);
        }

        return Color.FromArgb(255, 0x00, 0x78, 0xD4);
    }

#if FORGECUE_DEMO_HARNESS
    /// <summary>
    /// Enables display-only loopback hostname rewriting strictly during <c>--screenshot-demo</c> runs.
    /// Compiled out of production Release builds.
    /// </summary>
    public static bool IsDemoMode { get; set; }

    [GeneratedRegex(@"^(?:https?://)?(?:127\.0\.0\.1|\[::1\]|localhost)(?::\d+)?(?:/gotify|/bbdc)?/", RegexOptions.IgnoreCase)]
    private static partial Regex LoopbackPrefixRegex();
#endif

    /// <summary>
    /// Trims container display names (and strips ephemeral loopback prefixes strictly in demo harness builds).
    /// </summary>
    public static string SanitizeContainerDisplayName(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return string.Empty;
        }

        string trimmed = raw.Trim();
#if FORGECUE_DEMO_HARNESS
        if (!IsDemoMode)
        {
            return trimmed;
        }

        string stripped = LoopbackPrefixRegex().Replace(trimmed, string.Empty);
        return string.IsNullOrWhiteSpace(stripped) ? trimmed : stripped;
#else
        return trimmed;
#endif
    }

    public static string SanitizeHostnameForDisplay(string? hostname, string forge)
    {
        if (string.IsNullOrWhiteSpace(hostname))
        {
            return string.Empty;
        }

        string h = hostname.Trim();
#if FORGECUE_DEMO_HARNESS
        if (!IsDemoMode)
        {
            return h;
        }

        if (h.Contains("127.0.0.1", StringComparison.Ordinal) || h.Contains("[::1]", StringComparison.Ordinal))
        {
            return forge.ToLowerInvariant() switch
            {
                "github" => "github.com",
                "gitlab" => "gitlab.com",
                "bitbucket_dc" => "bitbucket.forgecue.internal",
                "sentry" => "sentry.io",
                "gotify" => "relay.forgecue.internal",
                "feed" => "releases.forgecue.dev",
                _ => "local.forgecue.dev",
            };
        }
#endif
        return h;
    }

    private static void RgbToHsl(byte rByte, byte gByte, byte bByte, out double h, out double s, out double l)
    {
        double r = rByte / 255.0;
        double g = gByte / 255.0;
        double b = bByte / 255.0;
        double max = Math.Max(r, Math.Max(g, b));
        double min = Math.Min(r, Math.Min(g, b));
        l = (max + min) / 2.0;

        if (Math.Abs(max - min) < 1e-6)
        {
            h = 0;
            s = 0;
            return;
        }

        double d = max - min;
        s = l > 0.5 ? d / (2.0 - max - min) : d / (max + min);

        if (Math.Abs(max - r) < 1e-6)
        {
            h = (g - b) / d + (g < b ? 6.0 : 0.0);
        }
        else if (Math.Abs(max - g) < 1e-6)
        {
            h = (b - r) / d + 2.0;
        }
        else
        {
            h = (r - g) / d + 4.0;
        }
        h /= 6.0;
    }

    private static void HslToRgb(double h, double s, double l, out byte r, out byte g, out byte b)
    {
        if (s < 1e-6)
        {
            byte v = (byte)Math.Clamp((int)Math.Round(l * 255.0), 0, 255);
            r = g = b = v;
            return;
        }

        double q = l < 0.5 ? l * (1.0 + s) : l + s - l * s;
        double p = 2.0 * l - q;
        r = (byte)Math.Clamp((int)Math.Round(HueToRgb(p, q, h + 1.0 / 3.0) * 255.0), 0, 255);
        g = (byte)Math.Clamp((int)Math.Round(HueToRgb(p, q, h) * 255.0), 0, 255);
        b = (byte)Math.Clamp((int)Math.Round(HueToRgb(p, q, h - 1.0 / 3.0) * 255.0), 0, 255);
    }

    private static double HueToRgb(double p, double q, double t)
    {
        if (t < 0.0) t += 1.0;
        if (t > 1.0) t -= 1.0;
        if (t < 1.0 / 6.0) return p + (q - p) * 6.0 * t;
        if (t < 0.5) return q;
        if (t < 2.0 / 3.0) return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        return p;
    }
}
