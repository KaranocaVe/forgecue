using System.Globalization;
using System.Text.RegularExpressions;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace ForgeCue.App.Services;

/// <summary>
/// Fluent 2 iconography, semantic Light/Dark brush resolution, WCAG label contrast clamping,
/// and display-name sanitization helpers verified against Microsoft's Segoe Fluent Icons table
/// and <c>microsoft/fluentui-system-icons</c> (MIT).
/// </summary>
public static partial class FluentIconHelper
{
    // Verified MIT Fluent 2 16x16 Regular path geometries (mirrors Styles/FluentIcons.xaml)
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
    public const string GlyphStatusCheck = "\uF13E";
    public const string GlyphStatusError = "\uF13D";
    public const string GlyphStatusExclamation = "\uF13C";
    public const string GlyphStatusSync = "\uF143";
    public const string GlyphGroupList = "\uF168";
    public const string GlyphSort = "\uE8CB";

    public static Geometry CreateGeometry(string pathData)
    {
        return (Geometry)XamlBindingHelper.ConvertValue(typeof(Geometry), pathData);
    }

    public static PathIcon CreatePathIcon(string pathData)
    {
        return new PathIcon { Data = CreateGeometry(pathData) };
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
            return new PathIcon
            {
                Data = CreateGeometry(pathData),
                Width = 16,
                Height = 16,
            };
        }
        return new FontIcon
        {
            Glyph = fallbackGlyph,
            FontSize = fontSize,
        };
    }

    public static IconElement CreateProviderIconElement(string forgeId, string category)
    {
        return (forgeId.ToLowerInvariant(), category.ToLowerInvariant()) switch
        {
            ("feed", _) or (_, "feed") => CreatePathIcon(Rss16),
            ("sentry", _) or (_, "observability") => new FontIcon { Glyph = GlyphBug },
            ("gotify" or "ntfy", _) or (_, "push_relay") => new FontIcon { Glyph = GlyphRinger },
            ("linear", _) or (_, "issue_tracker") => new FontIcon { Glyph = GlyphCheckboxComposite },
            ("discourse", _) or (_, "community") => new FontIcon { Glyph = GlyphComment },
            _ => CreatePathIcon(BranchRequest16),
        };
    }

    public static (SolidColorBrush Foreground, SolidColorBrush Background) ResolveProviderTint(
        string forgeId,
        string category,
        bool isDark)
    {
        return (forgeId.ToLowerInvariant(), category.ToLowerInvariant()) switch
        {
            ("sentry", _) or (_, "observability") => SemanticCritical(isDark),
            ("gotify" or "ntfy", _) or (_, "push_relay") => SemanticAttention(isDark),
            ("feed", _) or (_, "feed") => SemanticCaution(isDark),
            ("linear", _) or (_, "issue_tracker") => SemanticMerged(isDark),
            ("discourse", _) or (_, "community") => SemanticSuccess(isDark),
            ("github" or "gitlab" or "gitea" or "bitbucket" or "bitbucket_dc" or "gitee" or "gitcode" or "huggingface" or "gerrit", _)
                => SemanticAttention(isDark),
            _ => SemanticNeutral(isDark),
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
            if (s is "failure" or "failed")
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
            "open" or "reopened" or "success" or "passing" or "resolved" => SemanticSuccess(isDark),
            "merged" => SemanticMerged(isDark),
            "failure" or "failed" or "unresolved" => SemanticCritical(isDark),
            "in_progress" or "merge_queue" or "pending" => SemanticAttention(isDark),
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
        string st = (checksStatus ?? string.Empty).ToLowerInvariant();
        if (checksFailed > 0 || st == "failure")
        {
            var (fg, bg) = SemanticCritical(isDark);
            return (GlyphStatusError, fg, bg);
        }
        if (st == "success")
        {
            var (fg, bg) = SemanticSuccess(isDark);
            return (GlyphStatusCheck, fg, bg);
        }
        var (aFg, aBg) = SemanticAttention(isDark);
        return (GlyphStatusSync, aFg, aBg);
    }

    // Verified official Fluent 2 Light / Dark semantic tokens (Blueprint §3.2)
    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticSuccess(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(255, 0x6C, 0xCB, 0x5F)), new SolidColorBrush(Color.FromArgb(255, 0x39, 0x3D, 0x1B)))
        : (new SolidColorBrush(Color.FromArgb(255, 0x0F, 0x7B, 0x0F)), new SolidColorBrush(Color.FromArgb(255, 0xDF, 0xF6, 0xDD)));

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticCaution(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(255, 0xFC, 0xE1, 0x00)), new SolidColorBrush(Color.FromArgb(255, 0x43, 0x35, 0x19)))
        : (new SolidColorBrush(Color.FromArgb(255, 0x9D, 0x5D, 0x00)), new SolidColorBrush(Color.FromArgb(255, 0xFF, 0xF4, 0xCE)));

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticCritical(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(255, 0xFF, 0x99, 0xA4)), new SolidColorBrush(Color.FromArgb(255, 0x44, 0x27, 0x26)))
        : (new SolidColorBrush(Color.FromArgb(255, 0xC4, 0x2B, 0x1C)), new SolidColorBrush(Color.FromArgb(255, 0xFD, 0xE7, 0xE9)));

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticAttention(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(255, 0x60, 0xCD, 0xFF)), new SolidColorBrush(Color.FromArgb(0x28, 0x60, 0xCD, 0xFF)))
        : (new SolidColorBrush(Color.FromArgb(255, 0x00, 0x5F, 0xB8)), new SolidColorBrush(Color.FromArgb(0x18, 0x00, 0x5F, 0xB8)));

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticMerged(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(255, 0xC2, 0x97, 0xFF)), new SolidColorBrush(Color.FromArgb(0x2E, 0x89, 0x57, 0xE5)))
        : (new SolidColorBrush(Color.FromArgb(255, 0x82, 0x50, 0xDF)), new SolidColorBrush(Color.FromArgb(0x1F, 0x82, 0x50, 0xDF)));

    public static (SolidColorBrush Foreground, SolidColorBrush Background) SemanticNeutral(bool isDark) => isDark
        ? (new SolidColorBrush(Color.FromArgb(0xC5, 0xFF, 0xFF, 0xFF)), new SolidColorBrush(Color.FromArgb(0x14, 0xFF, 0xFF, 0xFF)))
        : (new SolidColorBrush(Color.FromArgb(0x9E, 0x00, 0x00, 0x00)), new SolidColorBrush(Color.FromArgb(0x0A, 0x00, 0x00, 0x00)));

    /// <summary>
    /// Computes WCAG contrast-safe Fluent 2 label brushes for arbitrary GitHub/GitLab hex colors
    /// (Light mode clamps HSL lightness &lt;= 0.36; Dark mode clamps HSL lightness &gt;= 0.72).
    /// </summary>
    public static (SolidColorBrush Foreground, SolidColorBrush Background, SolidColorBrush Border) ComputeAccessibleLabelColors(
        string? hex,
        bool isDark)
    {
        Color baseColor = ParseHexColor(hex);
        RgbToHsl(baseColor.R, baseColor.G, baseColor.B, out double h, out double s, out double l);

        double clampedL = isDark ? Math.Max(0.72, Math.Min(0.86, l)) : Math.Min(0.36, Math.Max(0.20, l));
        double clampedS = isDark ? Math.Min(0.85, Math.Max(s, 0.45)) : Math.Min(0.85, Math.Max(s, 0.40));
        HslToRgb(h, clampedS, clampedL, out byte fgR, out byte fgG, out byte fgB);

        byte fillAlpha = isDark ? (byte)0x38 : (byte)0x24;
        byte borderAlpha = isDark ? (byte)0x55 : (byte)0x45;

        return (
            new SolidColorBrush(Color.FromArgb(255, fgR, fgG, fgB)),
            new SolidColorBrush(Color.FromArgb(fillAlpha, baseColor.R, baseColor.G, baseColor.B)),
            new SolidColorBrush(Color.FromArgb(borderAlpha, baseColor.R, baseColor.G, baseColor.B))
        );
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

    /// <summary>
    /// Strips ephemeral loopback host prefixes (e.g. <c>127.0.0.1/Release Pipeline</c> -&gt; <c>Release Pipeline</c>)
    /// so local demo containers and self-hosted relays read cleanly across sidebar, inbox, and tray.
    /// </summary>
    public static string SanitizeContainerDisplayName(string? raw)
    {
        if (string.IsNullOrWhiteSpace(raw))
        {
            return string.Empty;
        }

        string trimmed = raw.Trim();
        string stripped = LoopbackPrefixRegex().Replace(trimmed, string.Empty);
        return string.IsNullOrWhiteSpace(stripped) ? trimmed : stripped;
    }

    public static string SanitizeHostnameForDisplay(string? hostname, string forge)
    {
        if (string.IsNullOrWhiteSpace(hostname))
        {
            return string.Empty;
        }

        string h = hostname.Trim();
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
        return h;
    }

    [GeneratedRegex(@"^(?:https?://)?(?:127\.0\.0\.1|\[::1\]|localhost)(?::\d+)?(?:/gotify|/bbdc)?/", RegexOptions.IgnoreCase)]
    private static partial Regex LoopbackPrefixRegex();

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
