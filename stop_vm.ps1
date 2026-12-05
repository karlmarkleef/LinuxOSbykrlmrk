$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"
$vmx = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"

Write-Host "Hard stopping VM..."
& $vmrun stop $vmx hard 2>&1
Start-Sleep -Seconds 5

Write-Host "=== VM List ==="
& $vmrun list 2>&1
