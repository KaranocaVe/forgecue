using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;

namespace ForgeCue.App.Services;

/// <summary>
/// Single centralized WinUI 3 visual-tree traversal utility shared across windows, pages, and dialogs.
/// </summary>
public static class VisualTreeExtensions
{
    public static T? FindNamedDescendant<T>(this DependencyObject? root, string name)
        where T : FrameworkElement
    {
        if (root is null || string.IsNullOrEmpty(name))
        {
            return null;
        }

        int count = VisualTreeHelper.GetChildrenCount(root);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed && string.Equals(typed.Name, name, StringComparison.Ordinal))
            {
                return typed;
            }

            T? nested = child.FindNamedDescendant<T>(name);
            if (nested is not null)
            {
                return nested;
            }
        }

        return null;
    }

    public static FrameworkElement? FindDescendantByTag(this DependencyObject? root, string tag)
    {
        if (root is null || string.IsNullOrEmpty(tag))
        {
            return null;
        }

        int count = VisualTreeHelper.GetChildrenCount(root);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(root, i);
            if (child is FrameworkElement fe && string.Equals(fe.Tag as string, tag, StringComparison.Ordinal))
            {
                return fe;
            }

            FrameworkElement? nested = child.FindDescendantByTag(tag);
            if (nested is not null)
            {
                return nested;
            }
        }

        return null;
    }

    public static T? FindAncestor<T>(this DependencyObject? source, DependencyObject? stopAt = null)
        where T : DependencyObject
    {
        DependencyObject? cur = source;
        while (cur is not null && !ReferenceEquals(cur, stopAt))
        {
            if (cur is T typed)
            {
                return typed;
            }

            cur = VisualTreeHelper.GetParent(cur);
        }

        return null;
    }

    public static bool HasAncestor<T>(this DependencyObject? source, DependencyObject? stopAt = null)
        where T : DependencyObject
    {
        return source.FindAncestor<T>(stopAt) is not null;
    }
}
