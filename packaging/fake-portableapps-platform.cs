using System;
using System.Threading;

internal static class FakePortableAppsPlatform
{
    private static void Main()
    {
        // The PowerShell acceptance test owns this process and terminates it
        // after both real PortableApps installers have completed.
        while (true)
        {
            Thread.Sleep(1000);
        }
    }
}
