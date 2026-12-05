$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"
$vmx = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"

Write-Host "Stopping VM if running..."
& $vmrun stop $vmx soft
Start-Sleep -Seconds 3

Write-Host "Starting VM..."
& $vmrun start $vmx nogui
Start-Sleep -Seconds 20

Write-Host "=== VM List ==="
& $vmrun list

Write-Host ""
Write-Host "=== VMware Log (tail 80 lines) ==="
Get-Content "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\vmware.log" -Tail 80
